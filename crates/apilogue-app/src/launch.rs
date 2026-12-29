//! UX-19: command-line launch requests, `.apilogue` / JSON file open-with
//! handling and single-instance forwarding between app processes.
//!
//! The first instance owns the data-directory write lock. A second launch with
//! the same data directory writes its request into `<data_dir>/instance-request.json`
//! (atomically), activates the existing window by PID and exits immediately.
//! The running instance polls that file every 250ms and applies the request.

use std::path::{Path, PathBuf};

use apilogue_core::{detect_pasted_request, looks_like_curl_command, looks_like_http_message};
use serde::{Deserialize, Serialize};

/// File used to hand a launch request from a second process to the owner.
pub const FORWARD_REQUEST_FILE: &str = "instance-request.json";

/// A request to open a file or import a cURL command / URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value")]
pub enum LaunchRequest {
    /// Open `.apilogue` bundle in the import preview modal.
    OpenBundle(PathBuf),
    /// Open a Postman / OpenAPI JSON / YAML collection file on the Import page.
    OpenCollection(PathBuf),
    /// Parse a cURL command, raw HTTP message or URL and add it as a request.
    ImportCurl(String),
}

/// Classify a file argument by extension (`.apilogue` vs collection document).
pub fn classify_file_argument(arg: &str) -> LaunchRequest {
    let path = PathBuf::from(arg);
    let is_bundle = path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("apilogue"));
    if is_bundle {
        LaunchRequest::OpenBundle(path)
    } else {
        LaunchRequest::OpenCollection(path)
    }
}

fn looks_like_curl_argument(arg: &str) -> bool {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return false;
    }
    if looks_like_curl_command(trimmed) || looks_like_http_message(trimmed) {
        return true;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return true;
    }
    detect_pasted_request(trimmed).is_ok()
}

/// Parse GUI process command-line arguments (already excluding argv[0]).
///
/// Supported forms:
/// - `<file.apilogue>` / `--open <file>` / `--file <file>` → [`LaunchRequest::OpenBundle`]
/// - `<collection.json|.yaml|.yml>` / `--open <file>` → [`LaunchRequest::OpenCollection`]
/// - `--curl <command>` / `-c <command>` or a bare cURL / HTTP / URL string →
///   [`LaunchRequest::ImportCurl`]
///
/// `--` stops flag parsing so the remaining first positional argument is
/// classified as a file or cURL / URL. Unknown flags are ignored.
pub fn parse_launch_args(args: &[String]) -> Option<LaunchRequest> {
    let mut i = 0;
    let mut positional_only = false;
    while i < args.len() {
        let arg = &args[i];
        if !positional_only && arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        if !positional_only && (arg == "--curl" || arg == "-c") {
            let value = args.get(i + 1)?.trim().to_string();
            if value.is_empty() {
                return None;
            }
            return Some(LaunchRequest::ImportCurl(value));
        }
        if !positional_only && matches!(arg.as_str(), "--open" | "--file" | "--import") {
            let value = args.get(i + 1)?;
            if value.trim().is_empty() {
                return None;
            }
            return Some(classify_file_argument(value));
        }
        if !positional_only && arg.starts_with('-') && arg.len() > 1 {
            // Unknown flag: skip it (and its value only for common `--flag value`
            // patterns would risk eating positional files, so just skip the flag).
            i += 1;
            continue;
        }
        if positional_only || !arg.starts_with('-') {
            let trimmed = arg.trim();
            if trimmed.is_empty() {
                i += 1;
                continue;
            }
            let path = Path::new(trimmed);
            let has_doc_extension = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "apilogue" | "json" | "yaml" | "yml"
                    )
                });
            if path.is_file() || has_doc_extension {
                return Some(classify_file_argument(trimmed));
            }
            if looks_like_curl_argument(trimmed) {
                return Some(LaunchRequest::ImportCurl(trimmed.to_string()));
            }
        }
        i += 1;
    }
    None
}

/// Path of the single-instance forwarding request file.
pub fn forward_request_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FORWARD_REQUEST_FILE)
}

/// Atomically write a forwarded request for the running instance.
pub fn write_forward_request(data_dir: &Path, request: &LaunchRequest) -> std::io::Result<()> {
    let bytes = serde_json::to_string_pretty(&serde_json::json!({
        "request": request,
    }))
    .map_err(std::io::Error::other)?;
    apilogue_storage::atomic_write(&forward_request_path(data_dir), bytes.as_bytes())
}

/// Read and consume a forwarded request (removes the file so it runs once).
/// Corrupted / partial files are removed and ignored.
pub fn take_forward_request(path: &Path) -> Option<LaunchRequest> {
    let bytes = std::fs::read(path).ok()?;
    let _ = std::fs::remove_file(path);
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    serde_json::from_value(value.get("request")?.clone()).ok()
}

/// Best-effort activation of the existing process's visible window (UX-19).
#[cfg(windows)]
pub fn focus_existing_window(pid: u32) {
    use core::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

    type Hwnd = *mut c_void;
    static TARGET_PID: AtomicU32 = AtomicU32::new(0);
    static FOUND: AtomicIsize = AtomicIsize::new(0);

    unsafe extern "system" {
        fn EnumWindows(
            cb: Option<unsafe extern "system" fn(Hwnd, isize) -> i32>,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
        fn IsWindowVisible(hwnd: Hwnd) -> i32;
        fn IsIconic(hwnd: Hwnd) -> i32;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn BringWindowToTop(hwnd: Hwnd) -> i32;
        fn SetForegroundWindow(hwnd: Hwnd) -> i32;
        fn GetForegroundWindow() -> Hwnd;
        fn GetCurrentThreadId() -> u32;
        fn AttachThreadInput(attach: u32, attach_to: u32, attach_flag: i32) -> i32;
        fn SwitchToThisWindow(hwnd: Hwnd, alt_tab: i32);
    }

    unsafe extern "system" fn enum_proc(hwnd: Hwnd, _lparam: isize) -> i32 {
        let mut window_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut window_pid);
        }
        if window_pid == TARGET_PID.load(Ordering::Relaxed)
            && unsafe { IsWindowVisible(hwnd) } != 0
        {
            FOUND.store(hwnd as isize, Ordering::Relaxed);
            return 0;
        }
        1
    }

    TARGET_PID.store(pid, Ordering::Relaxed);
    FOUND.store(0, Ordering::Relaxed);
    unsafe {
        EnumWindows(Some(enum_proc), 0);
        let raw = FOUND.load(Ordering::Relaxed);
        if raw != 0 {
            let hwnd = raw as Hwnd;
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, 9); // SW_RESTORE
            }
            ShowWindow(hwnd, 5); // SW_SHOW
            BringWindowToTop(hwnd);
            // Windows foreground-lock workaround: attach to the current
            // foreground thread's input queue while focusing the existing window.
            let fg = GetForegroundWindow();
            let fg_thread = if !fg.is_null() {
                let mut fg_pid = 0u32;
                GetWindowThreadProcessId(fg, &mut fg_pid)
            } else {
                0
            };
            let current = GetCurrentThreadId();
            let attached = fg_thread != 0
                && fg_thread != current
                && AttachThreadInput(current, fg_thread, 1) != 0;
            SetForegroundWindow(hwnd);
            SwitchToThisWindow(hwnd, 1);
            SetForegroundWindow(hwnd);
            if attached {
                AttachThreadInput(current, fg_thread, 0);
            }
        }
    }
}

#[cfg(not(windows))]
pub fn focus_existing_window(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::{
        classify_file_argument, forward_request_path, parse_launch_args, take_forward_request,
        write_forward_request, LaunchRequest,
    };
    use std::path::PathBuf;

    #[test]
    fn launch_args_parse_files_curl_and_urls() {
        let arg = |s: &str| vec![s.to_string()];

        assert_eq!(
            parse_launch_args(&arg(r"C:\tmp\team.apilogue")),
            Some(LaunchRequest::OpenBundle(PathBuf::from(
                r"C:\tmp\team.apilogue"
            )))
        );
        assert_eq!(
            parse_launch_args(&arg("api.collection.json")),
            Some(LaunchRequest::OpenCollection(PathBuf::from(
                "api.collection.json"
            )))
        );
        assert_eq!(
            parse_launch_args(&vec![
                "--open".to_string(),
                "docs/openapi.yaml".to_string()
            ]),
            Some(LaunchRequest::OpenCollection(PathBuf::from(
                "docs/openapi.yaml"
            )))
        );
        assert_eq!(
            parse_launch_args(&vec![
                "--file".to_string(),
                "bundle.APILOGUE".to_string()
            ]),
            Some(LaunchRequest::OpenBundle(PathBuf::from("bundle.APILOGUE")))
        );
        assert_eq!(
            parse_launch_args(&vec![
                "--curl".to_string(),
                "curl -X POST https://example.com/api -d 'a=1'".to_string()
            ]),
            Some(LaunchRequest::ImportCurl(
                "curl -X POST https://example.com/api -d 'a=1'".to_string()
            ))
        );
        assert_eq!(
            parse_launch_args(&arg("curl https://example.com/users")),
            Some(LaunchRequest::ImportCurl(
                "curl https://example.com/users".to_string()
            ))
        );
        assert_eq!(
            parse_launch_args(&arg("https://example.com/health")),
            Some(LaunchRequest::ImportCurl(
                "https://example.com/health".to_string()
            ))
        );
        // Unknown flags are ignored; no request with no positional input.
        assert_eq!(parse_launch_args(&arg("--some-flag")), None);
        assert_eq!(parse_launch_args(&[]), None);
        // `--` forces the next argument to be treated as positional.
        assert_eq!(
            parse_launch_args(&vec!["--".to_string(), "report.json".to_string()]),
            Some(LaunchRequest::OpenCollection(PathBuf::from(
                "report.json"
            )))
        );
        assert_eq!(
            classify_file_argument("x.apilogue"),
            LaunchRequest::OpenBundle(PathBuf::from("x.apilogue"))
        );
    }

    #[test]
    fn forward_request_roundtrip_is_one_shot_and_corrupt_safe() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-forward-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = forward_request_path(&dir);
        assert_eq!(take_forward_request(&path), None);

        let request = LaunchRequest::ImportCurl("curl https://example.com".into());
        write_forward_request(&dir, &request).unwrap();
        assert!(path.exists());
        assert_eq!(take_forward_request(&path), Some(request));
        assert!(!path.exists());
        assert_eq!(take_forward_request(&path), None);

        // Corrupt file is consumed and ignored.
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(take_forward_request(&path), None);
        assert!(!path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
