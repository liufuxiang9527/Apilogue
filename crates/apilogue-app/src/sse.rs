//! PRO-05 / PRO-12 SSE debugger: worker thread + pure helpers shared with the UI.

use apilogue_sse::{SseConnectOptions, SseConnection, SseEvent};
use apilogue_storage::SseEventData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SSE_MAX_EVENTS: usize = 500;
pub const SSE_DEFAULT_RETRY_MS: u64 = 3000;
pub const SSE_DEFAULT_EVENT_BYTES: usize = 1024 * 1024;
pub const SSE_MIN_EVENT_BYTES: usize = 1024;
pub const SSE_MAX_EVENT_BYTES: usize = 16 * 1024 * 1024;
pub const SSE_STREAM_READ_TIMEOUT_MS: u64 = 250;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SseStatus {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting { attempt: u32, delay_ms: u64 },
}

impl SseStatus {
    pub fn label(&self) -> String {
        match self {
            SseStatus::Disconnected => "未监听".into(),
            SseStatus::Connecting => "连接中…".into(),
            SseStatus::Connected => "监听中".into(),
            SseStatus::Reconnecting { attempt, delay_ms } => {
                format!("重连中（第 {attempt} 次，{delay_ms} ms）")
            }
        }
    }

    pub fn is_active(&self) -> bool {
        !matches!(self, SseStatus::Disconnected)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseLogEntry {
    pub time: String,
    pub event: String,
    pub data: String,
    pub id: Option<String>,
    pub retry_ms: Option<u64>,
    pub bytes: usize,
}

pub enum SseWorkerEvent {
    Connected { content_type: Option<String> },
    Reconnecting { attempt: u32, delay_ms: u64 },
    Message(SseEvent),
    Error(String),
    Closed { reason: String },
}

/// Parse the retry override input: empty / 0 = use server `retry:` or 3000 ms.
pub fn parse_sse_retry_ms(raw: &str) -> (u64, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (0, None);
    }
    match trimmed.parse::<u64>() {
        Ok(0) => (0, None),
        Ok(value) => {
            let clamped = value.clamp(100, 600_000);
            let warning = (clamped != value).then(|| {
                format!("SSE 重连间隔 `{trimmed}` 超出 100–600000 ms，已按 {clamped} ms 处理")
            });
            (clamped, warning)
        }
        Err(_) => (
            0,
            Some(format!(
                "SSE 重连间隔 `{trimmed}` 不是有效数字，已回退为使用服务器 retry / 默认 {SSE_DEFAULT_RETRY_MS} ms"
            )),
        ),
    }
}

/// Parse the max single-event byte limit input (1 KiB–16 MiB).
pub fn parse_sse_max_event_bytes(raw: &str) -> (usize, Option<String>) {
    let trimmed = raw.trim();
    match trimmed.parse::<usize>() {
        Ok(value) => {
            let clamped = value.clamp(SSE_MIN_EVENT_BYTES, SSE_MAX_EVENT_BYTES);
            let warning = (clamped != value).then(|| {
                format!(
                    "SSE 单条事件上限 `{trimmed}` 超出 {}–{} 字节，已按 {} 字节处理",
                    SSE_MIN_EVENT_BYTES, SSE_MAX_EVENT_BYTES, clamped
                )
            });
            (clamped, warning)
        }
        Err(_) => (
            SSE_DEFAULT_EVENT_BYTES,
            Some(format!(
                "SSE 单条事件上限 `{trimmed}` 不是有效数字，已回退为 {SSE_DEFAULT_EVENT_BYTES} 字节"
            )),
        ),
    }
}

/// PRO-12: convert session event entries into persisted history (newest first,
/// capped at `max`).
pub fn sse_history_from_logs(events: &[SseLogEntry], max: usize) -> Vec<SseEventData> {
    events
        .iter()
        .take(max)
        .map(|entry| SseEventData {
            time: entry.time.clone(),
            event: entry.event.clone(),
            data: entry.data.clone(),
            id: entry.id.clone(),
            retry_ms: entry.retry_ms,
            bytes: entry.bytes,
        })
        .collect()
}

/// PRO-12: restore persisted SSE events on startup.
pub fn sse_logs_from_history(events: &[SseEventData], max: usize) -> Vec<SseLogEntry> {
    events
        .iter()
        .take(max)
        .map(|entry| SseLogEntry {
            time: entry.time.clone(),
            event: entry.event.clone(),
            data: entry.data.clone(),
            id: entry.id.clone(),
            retry_ms: entry.retry_ms,
            bytes: entry.bytes,
        })
        .collect()
}

/// PRO-12: byte ranges of case-insensitive `query` occurrences in `text` for
/// search highlighting. Ranges always fall on valid UTF-8 char boundaries.
pub fn match_ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let query = query.trim();
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let lower_query = query.to_lowercase();
    if lower_query.is_empty() {
        return Vec::new();
    }
    let mut lower_text = String::with_capacity(text.len());
    let mut boundaries: Vec<(usize, usize)> = vec![(0, 0)];
    for (orig_idx, ch) in text.char_indices() {
        for lowered in ch.to_lowercase() {
            lower_text.push(lowered);
        }
        boundaries.push((orig_idx + ch.len_utf8(), lower_text.len()));
    }
    let mut ranges = Vec::new();
    let mut search_from = 0;
    while let Some(rel) = lower_text[search_from..].find(&lower_query) {
        let start_lower = search_from + rel;
        let end_lower = start_lower + lower_query.len();
        let to_orig = |lower: usize| {
            boundaries
                .iter()
                .find(|(_, lower_bound)| *lower_bound == lower)
                .map(|(orig, _)| *orig)
        };
        if let (Some(start), Some(end)) = (to_orig(start_lower), to_orig(end_lower)) {
            if start < end {
                ranges.push(start..end);
            }
        }
        search_from = end_lower;
        if search_from >= lower_text.len() {
            break;
        }
        // Advance on a char boundary.
        while search_from < lower_text.len() && !lower_text.is_char_boundary(search_from) {
            search_from += 1;
        }
    }
    ranges
}

/// Filter event log entries by event type / id / data (case-insensitive).
pub fn filter_sse_events<'a>(events: &'a [SseLogEntry], query: &str) -> Vec<&'a SseLogEntry> {
    let q = query.trim().to_lowercase();
    events
        .iter()
        .filter(|entry| {
            if q.is_empty() {
                return true;
            }
            entry.event.to_lowercase().contains(&q)
                || entry.data.to_lowercase().contains(&q)
                || entry
                    .id
                    .as_deref()
                    .map(|id| id.to_lowercase().contains(&q))
                    .unwrap_or(false)
        })
        .collect()
}

fn sleep_unless_cancelled(cancel: &AtomicBool, total_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(total_ms);
    while Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
    }
    cancel.load(Ordering::Relaxed)
}

/// Worker thread main loop: connects to the SSE endpoint, forwards events,
/// remembers `Last-Event-ID` / `retry:` across reconnects and reconnects with
/// server / configured retry delay unless cancelled.
pub fn sse_worker_main(
    options: SseConnectOptions,
    auto_reconnect: bool,
    retry_override_ms: u64,
    cancel: Arc<AtomicBool>,
    tx: Sender<SseWorkerEvent>,
) {
    let mut attempt: u32 = 0;
    let mut last_event_id: Option<String> = None;
    let mut server_retry_ms: Option<u64> = None;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(SseWorkerEvent::Closed {
                reason: "客户端断开".into(),
            });
            return;
        }
        let mut connect_options = options.clone();
        connect_options.last_event_id = last_event_id.clone();
        match SseConnection::connect(&connect_options) {
            Ok(mut connection) => {
                attempt = 0;
                let _ = tx.send(SseWorkerEvent::Connected {
                    content_type: connection.content_type().map(str::to_string),
                });
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = tx.send(SseWorkerEvent::Closed {
                            reason: "客户端断开".into(),
                        });
                        return;
                    }
                    match connection.read_events() {
                        Ok(events) => {
                            for event in events {
                                if let Some(id) = event.id.clone() {
                                    last_event_id = Some(id);
                                }
                                if let Some(retry) = event.retry_ms {
                                    server_retry_ms = Some(retry);
                                }
                                let _ = tx.send(SseWorkerEvent::Message(event));
                            }
                        }
                        Err(err) => {
                            if let Some(id) = connection.last_event_id() {
                                last_event_id = Some(id.to_string());
                            }
                            if let Some(retry) = connection.last_retry_ms() {
                                server_retry_ms = Some(retry);
                            }
                            if !auto_reconnect {
                                let _ = tx.send(SseWorkerEvent::Error(err.to_string()));
                                let _ = tx.send(SseWorkerEvent::Closed {
                                    reason: err.to_string(),
                                });
                                return;
                            }
                            if !err.is_closed() {
                                let _ = tx.send(SseWorkerEvent::Error(err.to_string()));
                            }
                            break;
                        }
                    }
                }
            }
            Err(err) => {
                let _ = tx.send(SseWorkerEvent::Error(err.to_string()));
                if !auto_reconnect {
                    let _ = tx.send(SseWorkerEvent::Closed {
                        reason: err.to_string(),
                    });
                    return;
                }
            }
        }
        attempt = attempt.saturating_add(1);
        let delay_ms = if retry_override_ms > 0 {
            retry_override_ms
        } else {
            server_retry_ms.unwrap_or(SSE_DEFAULT_RETRY_MS)
        }
        .clamp(100, 600_000);
        let _ = tx.send(SseWorkerEvent::Reconnecting { attempt, delay_ms });
        if sleep_unless_cancelled(&cancel, delay_ms) {
            let _ = tx.send(SseWorkerEvent::Closed {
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
    fn sse_helpers_parse_limits_filter_events_and_format_status() {
        assert_eq!(parse_sse_retry_ms(""), (0, None));
        assert_eq!(parse_sse_retry_ms("0"), (0, None));
        assert_eq!(parse_sse_retry_ms("1500"), (1500, None));
        assert_eq!(parse_sse_retry_ms("50").0, 100);
        assert_eq!(parse_sse_retry_ms("999999").0, 600_000);
        assert!(parse_sse_retry_ms("abc").1.unwrap().contains("回退"));
        assert_eq!(parse_sse_max_event_bytes("4096"), (4096, None));
        assert_eq!(parse_sse_max_event_bytes("10").0, SSE_MIN_EVENT_BYTES);
        assert_eq!(parse_sse_max_event_bytes("999999999").0, SSE_MAX_EVENT_BYTES);
        assert_eq!(parse_sse_max_event_bytes("oops").0, SSE_DEFAULT_EVENT_BYTES);

        let events = vec![
            SseLogEntry {
                time: "12:00:00".into(),
                event: "message".into(),
                data: "hello world".into(),
                id: Some("1".into()),
                retry_ms: None,
                bytes: 11,
            },
            SseLogEntry {
                time: "12:00:01".into(),
                event: "update".into(),
                data: "{\"ok\":true}".into(),
                id: Some("evt-2".into()),
                retry_ms: Some(1500),
                bytes: 11,
            },
        ];
        assert_eq!(filter_sse_events(&events, "").len(), 2);
        assert_eq!(filter_sse_events(&events, "update").len(), 1);
        assert_eq!(filter_sse_events(&events, "hello").len(), 1);
        assert_eq!(filter_sse_events(&events, "EVT-2").len(), 1);
        assert_eq!(filter_sse_events(&events, "missing").len(), 0);

        assert_eq!(SseStatus::Disconnected.label(), "未监听");
        assert!(!SseStatus::Disconnected.is_active());
        assert!(SseStatus::Connecting.is_active());
        assert!(SseStatus::Connected.is_active());
        assert_eq!(
            SseStatus::Reconnecting {
                attempt: 2,
                delay_ms: 1500
            }
            .label(),
            "重连中（第 2 次，1500 ms）"
        );
    }

    #[test]
    fn sse_history_roundtrips_and_caps_events() {
        let logs = vec![
            SseLogEntry {
                time: "12:00:02".into(),
                event: "update".into(),
                data: "{\"n\":2}".into(),
                id: Some("2".into()),
                retry_ms: Some(2000),
                bytes: 7,
            },
            SseLogEntry {
                time: "12:00:01".into(),
                event: "message".into(),
                data: "hello".into(),
                id: None,
                retry_ms: None,
                bytes: 5,
            },
        ];
        let history = sse_history_from_logs(&logs, SSE_MAX_EVENTS);
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].event, "update");
        assert_eq!(history[0].id.as_deref(), Some("2"));
        assert_eq!(history[0].retry_ms, Some(2000));
        let restored = sse_logs_from_history(&history, SSE_MAX_EVENTS);
        assert_eq!(restored, logs);
        assert_eq!(sse_history_from_logs(&logs, 1).len(), 1);
        assert_eq!(sse_logs_from_history(&history, 1).len(), 1);
    }

    #[test]
    fn sse_highlight_match_ranges_are_case_insensitive_and_unicode_safe() {
        assert_eq!(match_ranges("Hello world, hello!", "HELLO"), vec![0..5, 13..18]);
        assert_eq!(match_ranges("abc", ""), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(match_ranges("", "abc"), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(match_ranges("no match", "xyz"), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(match_ranges("Äpfel und äpfel", "äpfel"), vec![0..6, 11..17]);
        let text = "{\"msg\":\"needle\",\"Needle\":2}";
        let ranges = match_ranges(text, "needle");
        assert_eq!(ranges.len(), 2);
        assert_eq!(&text[ranges[0].clone()], "needle");
        assert_eq!(&text[ranges[1].clone()], "Needle");
    }
}
