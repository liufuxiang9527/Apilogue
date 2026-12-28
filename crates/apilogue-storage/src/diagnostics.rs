//! Crash diagnostics helpers (DATA-08): persistent panic report + one-shot
//! startup notice marker.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const CRASH_LOG_FILE: &str = "crash.log";
pub const CRASH_MARKER_FILE: &str = "crash.pending";

/// Path of the crash report stored inside `data_dir`.
pub fn crash_log_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CRASH_LOG_FILE)
}

/// Marker file indicating that a crash report has not been reported yet.
pub fn crash_marker_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CRASH_MARKER_FILE)
}

/// Write a crash report (overwriting any previous `crash.log`) and mark it as
/// pending so the next launch can notify the user. Never panics on write errors.
pub fn write_crash_report(
    data_dir: &Path,
    message: &str,
    location: &str,
    backtrace: &str,
    timestamp_ms: u64,
) -> io::Result<PathBuf> {
    fs::create_dir_all(data_dir)?;
    let log_path = crash_log_path(data_dir);
    let report = format!(
        "Apilogue Crash Report\nTimestamp (Unix ms): {timestamp_ms}\nMessage: {message}\nLocation: {location}\n\nBacktrace:\n{backtrace}\n"
    );
    fs::write(&log_path, report.as_bytes())?;
    let marker = crash_marker_path(data_dir);
    fs::write(&marker, format!("{timestamp_ms}\n{message}\n").as_bytes())?;
    Ok(log_path)
}

/// If a crash marker exists, remove it and return a user-facing notice with
/// the crash log path. The crash log itself is preserved for diagnostics
/// export. Returns `None` when there is no pending crash report.
pub fn take_crash_notice(data_dir: &Path) -> Option<String> {
    let marker = crash_marker_path(data_dir);
    if !marker.exists() {
        return None;
    }
    let _ = fs::remove_file(&marker);
    Some("检测到上次运行异常退出，已写入崩溃日志（草稿已恢复）".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-diag-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn crash_report_is_written_and_notice_is_one_shot() {
        let dir = temp_dir("crash");
        assert_eq!(take_crash_notice(&dir), None);
        let path = write_crash_report(&dir, "boom\nsecond line", "src/app.rs:10:2", "frame 0", 1_700_000_000_123).unwrap();
        assert_eq!(path, crash_log_path(&dir));
        assert!(crash_marker_path(&dir).exists());
        let log = fs::read_to_string(&path).unwrap();
        assert!(log.contains("Timestamp (Unix ms): 1700000000123"), "{log}");
        assert!(log.contains("Message: boom"), "{log}");
        assert!(log.contains("Location: src/app.rs:10:2"), "{log}");
        assert!(log.contains("frame 0"), "{log}");

        let notice = take_crash_notice(&dir).expect("pending notice");
        assert!(notice.contains("异常退出"), "{notice}");
        assert!(notice.contains("崩溃日志"), "{notice}");
        assert!(!crash_marker_path(&dir).exists());
        assert!(path.exists(), "crash log is preserved");
        assert_eq!(take_crash_notice(&dir), None);
        let _ = fs::remove_dir_all(&dir);
    }
}
