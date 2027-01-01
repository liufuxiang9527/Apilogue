//! App-side gRPC debugger state types and parsing helpers (PRO-06 / PRO-10).

use apilogue_grpc::{GrpcCallKind, GrpcMethodInfo, GrpcSchema, GrpcStatus};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrpcCallPhase {
    Idle,
    /// Request sent / stream opening; waiting for response headers.
    Starting,
    /// Streaming call open (client / server / bidi).
    Open,
    /// Completed successfully (grpc-status 0).
    Ok,
    /// Finished with a non-OK status or transport error.
    Error,
}

impl GrpcCallPhase {
    pub fn is_active(self) -> bool {
        matches!(self, GrpcCallPhase::Starting | GrpcCallPhase::Open)
    }
    pub fn label(self) -> &'static str {
        match self {
            GrpcCallPhase::Idle => "未调用",
            GrpcCallPhase::Starting => "调用中…",
            GrpcCallPhase::Open => "流已打开",
            GrpcCallPhase::Ok => "调用成功",
            GrpcCallPhase::Error => "调用失败",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrpcLogDirection {
    System,
    Outgoing,
    Incoming,
}

impl GrpcLogDirection {
    pub fn label(self) -> &'static str {
        match self {
            GrpcLogDirection::System => "SYS",
            GrpcLogDirection::Outgoing => "SEND",
            GrpcLogDirection::Incoming => "RECV",
        }
    }
}

#[derive(Clone, Debug)]
pub struct GrpcLogEntry {
    pub time: String,
    pub direction: GrpcLogDirection,
    pub label: String,
    pub text: String,
    pub bytes: usize,
}

impl GrpcLogEntry {
    pub fn new(
        time: String,
        direction: GrpcLogDirection,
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

pub const GRPC_MAX_LOGS: usize = 200;
pub const GRPC_DEFAULT_DEADLINE_MS: u64 = 30_000;

/// Parse `name: value` metadata lines. Invalid lines return a Chinese error.
pub fn parse_grpc_metadata(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(format!(
                "Metadata 第 {} 行格式无效（需要 `name: value`）：{line}",
                index + 1
            ));
        };
        let name = name.trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err(format!("Metadata 第 {} 行缺少名称", index + 1));
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
        {
            return Err(format!(
                "Metadata 第 {} 行名称 `{name}` 无效（仅允许小写字母 / 数字 / - _ .）",
                index + 1
            ));
        }
        if name.starts_with(':') {
            return Err(format!(
                "Metadata 第 {} 行不能覆盖 HTTP/2 伪首部 `{name}`",
                index + 1
            ));
        }
        out.push((name, value.trim().to_string()));
    }
    Ok(out)
}

/// Import directories: one per line, `;` also accepted as separator.
pub fn parse_grpc_import_paths(text: &str) -> Vec<PathBuf> {
    text.split(['\n', '\r', ';'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect()
}

pub fn parse_grpc_deadline_ms(raw: &str, fallback: u64) -> (u64, Option<String>) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (fallback, None);
    }
    match trimmed.parse::<u64>() {
        Ok(v) if (100..=3_600_000).contains(&v) => (v, None),
        Ok(v) => (
            v.clamp(100, 3_600_000),
            Some(format!(
                "Deadline 超出范围（100–3600000 ms），已调整为 {} ms",
                v.clamp(100, 3_600_000)
            )),
        ),
        Err(_) => (
            fallback,
            Some(format!(
                "Deadline 无效（需 100–3600000 ms），已使用 {fallback} ms"
            )),
        ),
    }
}

pub fn grpc_schema_summary(schema: &GrpcSchema) -> String {
    let methods = schema.methods();
    let services = schema.services.len();
    let files = schema.files.len();
    format!(
        "{} 个 service · {} 个方法 · {} 个 proto 文件",
        services,
        methods.len(),
        files
    )
}

pub fn grpc_methods_from_schema(schema: &GrpcSchema) -> Vec<GrpcMethodInfo> {
    schema.methods()
}

pub fn grpc_status_summary(status: &GrpcStatus) -> String {
    if status.message.trim().is_empty() {
        format!("{} {}", status.code, status.name)
    } else {
        format!("{} {} · {}", status.code, status.name, status.message)
    }
}

pub fn grpc_kind_label(kind: GrpcCallKind) -> &'static str {
    kind.short_label()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grpc_helpers_parse_metadata_paths_and_deadline() {
        let metadata = parse_grpc_metadata(
            "authorization: Bearer abc\n# comment\ntrace-bin: aGVsbG8=\n\n",
        )
        .unwrap();
        assert_eq!(
            metadata,
            vec![
                ("authorization".to_string(), "Bearer abc".to_string()),
                ("trace-bin".to_string(), "aGVsbG8=".to_string()),
            ]
        );
        assert!(parse_grpc_metadata("bad-line").is_err());
        assert!(parse_grpc_metadata(":authority: x").is_err());
        assert_eq!(
            parse_grpc_import_paths("protos\n; common\r\nthird"),
            vec![
                PathBuf::from("protos"),
                PathBuf::from("common"),
                PathBuf::from("third")
            ]
        );
        assert_eq!(parse_grpc_deadline_ms("5000", 30000), (5000, None));
        let (v, warn) = parse_grpc_deadline_ms("10", 30000);
        assert_eq!(v, 100);
        assert!(warn.is_some());
        let (v, warn) = parse_grpc_deadline_ms("abc", 30000);
        assert_eq!(v, 30000);
        assert!(warn.is_some());
    }
}
