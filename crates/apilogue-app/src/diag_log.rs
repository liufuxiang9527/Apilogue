//! DATA-07: lightweight local diagnostic logging with levels, redaction and
//! a structured diagnostic package export.
//!
//! Logs are stored as JSON lines in `<data_dir>/logs/apilogue.log` (bounded
//! in-memory ring for the About page / exports) and never include headers,
//! tokens, cookies, request bodies or full secrets — messages pass through
//! [`redact_diag_text`] before being stored.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DIAG_LOG_DIR: &str = "logs";
pub const DIAG_LOG_FILE: &str = "apilogue.log";
/// Maximum number of entries kept in memory for about-page counts / quick export.
pub const DIAG_LOG_RING_LIMIT: usize = 500;
/// Maximum lines read back from disk when collecting entries for export.
pub const DIAG_LOG_READ_LIMIT: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl DiagLevel {
    pub const ALL: [DiagLevel; 5] = [
        DiagLevel::Trace,
        DiagLevel::Debug,
        DiagLevel::Info,
        DiagLevel::Warn,
        DiagLevel::Error,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            DiagLevel::Trace => "trace",
            DiagLevel::Debug => "debug",
            DiagLevel::Info => "info",
            DiagLevel::Warn => "warn",
            DiagLevel::Error => "error",
        }
    }

    pub fn parse(raw: &str) -> Option<DiagLevel> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "trace" => Some(DiagLevel::Trace),
            "debug" => Some(DiagLevel::Debug),
            "info" => Some(DiagLevel::Info),
            "warn" | "warning" => Some(DiagLevel::Warn),
            "error" | "err" => Some(DiagLevel::Error),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DiagLevel::Trace => "跟踪",
            DiagLevel::Debug => "调试",
            DiagLevel::Info => "信息",
            DiagLevel::Warn => "警告",
            DiagLevel::Error => "错误",
        }
    }
}

/// One structured diagnostic log line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagEntry {
    pub timestamp_ms: u64,
    pub level: DiagLevel,
    pub target: String,
    pub message: String,
}

impl DiagEntry {
    /// Build a redacted entry stamped with the current UTC epoch millis.
    pub fn new(level: DiagLevel, target: impl Into<String>, message: impl AsRef<str>) -> Self {
        Self {
            timestamp_ms: now_ms(),
            level,
            target: target.into(),
            message: redact_diag_text(message.as_ref()),
        }
    }

    pub fn to_json_line(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `<data_dir>/logs` directory.
pub fn diag_log_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIAG_LOG_DIR)
}

/// `<data_dir>/logs/apilogue.log` path.
pub fn diag_log_path(data_dir: &Path) -> PathBuf {
    diag_log_dir(data_dir).join(DIAG_LOG_FILE)
}

/// DATA-07: redact credentials / sensitive header lines / URL userinfo from a
/// diagnostic message. Preserves `{{variable}}` templates.
pub fn redact_diag_text(input: &str) -> String {
    fn re(cell: &'static OnceLock<regex::Regex>, pattern: &str) -> &'static regex::Regex {
        cell.get_or_init(|| regex::Regex::new(pattern).expect("valid diagnostic redaction regex"))
    }
    static HEADERS: OnceLock<regex::Regex> = OnceLock::new();
    static QUERY: OnceLock<regex::Regex> = OnceLock::new();
    static USERINFO: OnceLock<regex::Regex> = OnceLock::new();
    static AUTH_SCHEME: OnceLock<regex::Regex> = OnceLock::new();

    let mut out = input.to_string();
    {
        let headers = re(
            &HEADERS,
            r"(?im)^(\s*(?:authorization|proxy-authorization|cookie|set-cookie|x-api-key|api-key|x-auth-token)\s*:\s*)(.+)$",
        );
        out = headers.replace_all(&out, "$1***").into_owned();
    }
    {
        let userinfo = re(
            &USERINFO,
            r"(?i)(https?://[^/\s:@]+:)([^@\s/]+)(@)",
        );
        out = userinfo.replace_all(&out, "${1}***${3}").into_owned();
    }
    {
        let query = re(
            &QUERY,
            r#"(?i)\b(token|access_token|refresh_token|id_token|api_key|apikey|secret|client_secret|password|passwd|pwd|authorization|session|signature|sig)=([^&\s"'{}]+)"#,
        );
        out = query.replace_all(&out, "${1}=***").into_owned();
    }
    {
        let auth = re(
            &AUTH_SCHEME,
            r"(?i)\b(Bearer|Basic|Token)\s+([A-Za-z0-9._~+/=-]{4,})",
        );
        out = auth.replace_all(&out, "${1} ***").into_owned();
    }
    out
}

struct DiagState {
    data_dir: Option<PathBuf>,
    writable: bool,
    entries: VecDeque<DiagEntry>,
}

fn state() -> &'static Mutex<DiagState> {
    static STATE: OnceLock<Mutex<DiagState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(DiagState {
            data_dir: None,
            writable: false,
            entries: VecDeque::new(),
        })
    })
}

/// Initialize the logger for a data directory. Existing log lines are loaded
/// into the in-memory ring; `writable = false` (read-only instance mode) keeps
/// logging in memory only and never touches disk.
pub fn init_diag_log(data_dir: &Path, writable: bool) {
    let existing = if writable {
        let _ = std::fs::create_dir_all(diag_log_dir(data_dir));
        read_log_file(data_dir)
    } else {
        read_log_file(data_dir)
    };
    if let Ok(mut guard) = state().lock() {
        guard.data_dir = Some(data_dir.to_path_buf());
        guard.writable = writable;
        guard.entries.clear();
        let skip = existing.len().saturating_sub(DIAG_LOG_RING_LIMIT);
        for entry in existing.into_iter().skip(skip) {
            guard.entries.push_back(entry);
        }
    }
}

/// Append a diagnostic entry (level + target + redacted message).
pub fn log_diag(level: DiagLevel, target: &str, message: impl AsRef<str>) {
    let entry = DiagEntry::new(level, target, message);
    let mut file_info: Option<(PathBuf, String)> = None;
    if let Ok(mut guard) = state().lock() {
        if guard.entries.len() >= DIAG_LOG_RING_LIMIT {
            guard.entries.pop_front();
        }
        guard.entries.push_back(entry.clone());
        if guard.writable {
            if let Some(dir) = &guard.data_dir {
                file_info = Some((diag_log_path(dir), entry.to_json_line()));
            }
        }
    }
    if let Some((path, line)) = file_info {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn read_log_file(data_dir: &Path) -> Vec<DiagEntry> {
    let Ok(text) = std::fs::read_to_string(diag_log_path(data_dir)) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(DIAG_LOG_READ_LIMIT);
    lines[start..]
        .iter()
        .filter_map(|line| serde_json::from_str::<DiagEntry>(line.trim()).ok())
        .collect()
}

/// Entries read from `<data_dir>/logs/apilogue.log` (fallback to the in-memory
/// ring when the log file is missing / unreadable).
pub fn collect_diag_entries(data_dir: &Path) -> Vec<DiagEntry> {
    let from_file = read_log_file(data_dir);
    if !from_file.is_empty() {
        return from_file;
    }
    recent_diag_entries()
}

/// In-memory ring snapshot (oldest first).
pub fn recent_diag_entries() -> Vec<DiagEntry> {
    state()
        .lock()
        .map(|guard| guard.entries.iter().cloned().collect())
        .unwrap_or_default()
}

/// Number of entries in the in-memory ring.
pub fn recent_diag_count() -> usize {
    state().lock().map(|guard| guard.entries.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{redact_diag_text, DiagEntry, DiagLevel};

    #[test]
    fn diagnostic_levels_and_redaction_scrub_secrets() {
        assert_eq!(DiagLevel::parse("WARN"), Some(DiagLevel::Warn));
        assert_eq!(DiagLevel::parse("err"), Some(DiagLevel::Error));
        assert_eq!(DiagLevel::parse("unknown"), None);
        assert_eq!(DiagLevel::Info.as_str(), "info");
        assert_eq!(DiagLevel::Error.label(), "错误");
        assert_eq!(DiagLevel::ALL.len(), 5);

        let raw = "GET https://alice:pass123@api.example.com/x?token=abc&ok=1\nAuthorization: Bearer secret-token-123\nCookie: sid=cookie-secret\nClient secret=raw-secret&client_secret=zzz";
        let redacted = redact_diag_text(raw);
        assert!(redacted.contains("alice:***@api.example.com/x?token=***&ok=1"), "{redacted}");
        assert!(redacted.contains("Authorization: ***"), "{redacted}");
        assert!(redacted.contains("Cookie: ***"), "{redacted}");
        assert!(redacted.contains("client_secret=***"), "{redacted}");
        for leaked in ["pass123", "secret-token-123", "cookie-secret", "zzz"] {
            assert!(!redacted.contains(leaked), "leaked {leaked}: {redacted}");
        }
        // Template references stay readable.
        let templated = redact_diag_text("GET https://api.example.com?token={{token}}");
        assert!(templated.contains("token={{token}}"), "{templated}");

        let entry = DiagEntry::new(
            DiagLevel::Warn,
            "http",
            "请求失败 https://bob:secretpwd@example.com/a?api_key=abc123",
        );
        assert_eq!(entry.level, DiagLevel::Warn);
        assert_eq!(entry.target, "http");
        assert!(entry.timestamp_ms > 0);
        assert!(entry.message.contains("bob:***@example.com/a?api_key=***"), "{}", entry.message);
        assert!(!entry.message.contains("secretpwd") && !entry.message.contains("abc123"));
        let line = entry.to_json_line();
        let parsed: DiagEntry = serde_json::from_str(&line).unwrap();
        assert_eq!(parsed, entry);
        assert!(line.contains("\"level\":\"warn\""), "{line}");
    }
}
