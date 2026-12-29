//! REQ-29 OAuth 2.0 boundary helpers: loopback callback listener with
//! automatic port fallback, minimal HTTP callback handling for the
//! authorization-code flow, and best-effort browser launch.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Result of a successful loopback authorization callback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthCallbackOutcome {
    pub code: String,
}

/// Bind a loopback listener for the authorization-code redirect.
///
/// Tries `preferred_port`, then the next 9 ports before failing with a
/// readable Chinese message (requirement: automatic port switch when the
/// callback port is occupied, or a clear hint when all candidates fail).
/// `preferred_port == 0` lets the OS pick an ephemeral port.
pub fn bind_oauth_callback_listener(preferred_port: u16) -> Result<(TcpListener, u16), String> {
    if preferred_port == 0 {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .map_err(|err| format!("无法绑定 OAuth 本地回调端口（系统分配）：{err}"))?;
        let port = listener
            .local_addr()
            .map_err(|err| format!("读取回调端口失败：{err}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|err| format!("设置回调监听为非阻塞失败：{err}"))?;
        return Ok((listener, port));
    }
    let start = preferred_port;
    let end = preferred_port.saturating_add(9).min(65535);
    let mut last_err = String::new();
    for port in start..=end {
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => {
                listener
                    .set_nonblocking(true)
                    .map_err(|err| format!("设置回调监听为非阻塞失败：{err}"))?;
                return Ok((listener, port));
            }
            Err(err) => last_err = err.to_string(),
        }
    }
    Err(format!(
        "无法绑定 OAuth 本地回调端口 {start}–{end}（均被占用或不可用）：{last_err}；请关闭占用程序或在授权面板修改回调端口"
    ))
}

fn read_http_request_line(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.len() >= 16 * 1024 || buf.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(_) => break,
        }
    }
    if buf.is_empty() {
        return None;
    }
    String::from_utf8_lossy(&buf)
        .lines()
        .next()
        .map(|line| line.trim().to_string())
}

fn send_callback_response(stream: &mut TcpStream, status: u16, title: &str, body: &str) {
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Apilogue OAuth</title></head><body style=\"font-family:system-ui;background:#0b1322;color:#e8eff9;padding:40px\"><h2>{}</h2><p>{}</p></body></html>",
        html_escape(title),
        html_escape(body)
    );
    let response = format!(
        "HTTP/1.1 {status} {title}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Wait (blocking) for the browser redirect on `listener`.
///
/// Polls with a short non-blocking loop so the `cancel` flag and timeout are
/// honoured promptly. Non-callback paths (e.g. `/favicon.ico`) are answered
/// 404 and ignored so the wait continues. The first `/callback` request is
/// parsed with [`apilogue_core::parse_oauth_callback_input`] (validating the
/// `state` and surfacing provider `error` parameters).
pub fn wait_oauth_callback(
    listener: TcpListener,
    expected_state: &str,
    timeout_ms: u64,
    cancel: &AtomicBool,
) -> Result<OAuthCallbackOutcome, String> {
    let start = Instant::now();
    let timeout = Duration::from_millis(timeout_ms.max(100));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消等待授权回调".into());
        }
        if start.elapsed() >= timeout {
            return Err(format!(
                "等待授权回调超时（{} 秒）：请重新生成授权链接，或在弹窗中手动粘贴回调 URL / 授权码",
                timeout.as_secs().max(1)
            ));
        }
        match listener.accept() {
            Ok((mut stream, _addr)) => {
                let Some(first_line) = read_http_request_line(&mut stream) else {
                    continue;
                };
                let mut parts = first_line.split_whitespace();
                let method = parts.next().unwrap_or("");
                let target = parts.next().unwrap_or("");
                if method != "GET" {
                    send_callback_response(
                        &mut stream,
                        405,
                        "Method Not Allowed",
                        "仅支持 GET 回调请求",
                    );
                    continue;
                }
                let path = target.split('?').next().unwrap_or("");
                if path != "/callback" {
                    send_callback_response(
                        &mut stream,
                        404,
                        "Not Found",
                        "未知路径；请访问本次授权生成的 redirect_uri",
                    );
                    continue;
                }
                match apilogue_core::parse_oauth_callback_input(target, Some(expected_state)) {
                    Ok(code) => {
                        send_callback_response(
                            &mut stream,
                            200,
                            "OK",
                            "Apilogue 已完成 OAuth 授权，可以关闭此页面并返回应用。",
                        );
                        return Ok(OAuthCallbackOutcome { code });
                    }
                    Err(err) => {
                        send_callback_response(&mut stream, 400, "Bad Request", &err);
                        return Err(err);
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(30));
            }
            Err(err) => return Err(format!("接收授权回调失败：{err}")),
        }
    }
}

/// Send a prepared OAuth form request through the blocking HTTP transport.
/// Returns `(status, body_text)`; non-2xx statuses are returned (not errors)
/// so callers can classify OAuth error payloads.
pub fn post_oauth_form(
    request: &apilogue_core::OAuthTokenRequest,
    construct_error_prefix: &str,
    send_error_prefix: &str,
) -> Result<(u16, String), String> {
    use apilogue_core::{Body, KeyValue, Method, RequestSpec};
    let mut spec = RequestSpec::new(Method::Post, request.url.clone());
    spec.headers = vec![
        KeyValue::new("Accept", "application/json"),
        KeyValue::new("Content-Type", "application/x-www-form-urlencoded"),
    ];
    spec.body = Some(Body::Raw {
        content_type: "application/x-www-form-urlencoded".into(),
        content: request.body.clone(),
    });
    spec.timeout_ms = Some(15_000);
    spec.follow_redirects = true;
    let (prepared, _) = apilogue_core::prepare(&spec, &std::collections::BTreeMap::new())
        .map_err(|err| format!("{construct_error_prefix}{err}"))?;
    let response = apilogue_http::send(&prepared)
        .map_err(|err| format!("{send_error_prefix}{err}"))?;
    Ok((response.status, response.body_text))
}

/// REQ-29: poll the token endpoint until the device flow succeeds, is denied,
/// expires or is cancelled. `slow_down` increases the interval by 5 seconds.
#[allow(clippy::too_many_arguments)]
pub fn poll_oauth_device_code(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    device_code: &str,
    initial_interval_secs: u64,
    expires_in_secs: u64,
    cancel: std::sync::Arc<AtomicBool>,
) -> Result<apilogue_core::OAuthTokenData, String> {
    let deadline = Instant::now() + Duration::from_secs(expires_in_secs.max(1));
    let mut interval = initial_interval_secs.clamp(1, 60);
    loop {
        // Sleep in 50 ms slices so cancellation is prompt.
        let sleep_until = Instant::now() + Duration::from_secs(interval);
        while Instant::now() < sleep_until {
            if cancel.load(Ordering::Relaxed) {
                return Err("已取消设备码轮询".into());
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "设备码已过期（expired_token）：请在 {expires_in_secs} 秒内完成授权后重试"
                ));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("已取消设备码轮询".into());
        }
        if Instant::now() >= deadline {
            return Err(format!(
                "设备码已过期（expired_token）：请在 {expires_in_secs} 秒内完成授权后重试"
            ));
        }
        let request = apilogue_core::build_oauth_device_token_request(
            token_url,
            client_id,
            client_secret,
            device_code,
        )?;
        let (status, body) =
            post_oauth_form(&request, "构建设备码轮询请求失败：", "请求 Token 端点失败：")?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        match apilogue_core::classify_oauth_device_token_response(status, &body, now_ms) {
            apilogue_core::OAuthDeviceTokenPoll::Pending => continue,
            apilogue_core::OAuthDeviceTokenPoll::SlowDown => {
                interval = (interval + 5).min(60);
                continue;
            }
            apilogue_core::OAuthDeviceTokenPoll::Denied => {
                return Err("设备授权被拒绝（access_denied）：用户拒绝了授权请求".into())
            }
            apilogue_core::OAuthDeviceTokenPoll::Expired => {
                return Err(format!(
                    "设备码已过期（expired_token）：请在 {expires_in_secs} 秒内完成授权后重试"
                ))
            }
            apilogue_core::OAuthDeviceTokenPoll::Failed(message) => return Err(message),
            apilogue_core::OAuthDeviceTokenPoll::Token(data) => return Ok(data),
        }
    }
}

/// Best-effort launch of the system browser. Returns `Err` with manual
/// fallback guidance when the process cannot be spawned.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    let url = url.trim();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("仅支持打开 http / https 授权链接".into());
    }
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(url).spawn();
    match spawned {
        Ok(_) => Ok(()),
        Err(err) => Err(format!(
            "无法自动打开浏览器（{err}）；请复制授权链接手动打开，或粘贴回调 URL / 授权码"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;
    use std::sync::Arc;

    #[test]
    fn oauth_callback_listener_switches_port_and_handles_callback() {
        // Hold one free port so bind_oauth_callback_listener must switch.
        let (hold, occupied) = loop {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            if (1024..65000).contains(&port) {
                break (listener, port);
            }
        };
        let (listener, actual) = bind_oauth_callback_listener(occupied).unwrap();
        assert_ne!(actual, occupied);
        assert!(actual > occupied && actual <= occupied + 9);
        let addr = listener.local_addr().unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let worker = std::thread::spawn(move || {
            // A non-callback path is answered 404 and ignored.
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .write_all(b"GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .unwrap();
            let mut scratch = [0u8; 512];
            let _ = stream.read(&mut scratch);
            // Then send the real callback request.
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .write_all(
                    b"GET /callback?code=cb-code&state=st-1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
                )
                .unwrap();
            let mut response = Vec::new();
            let mut buf = [0u8; 1024];
            loop {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        response.extend_from_slice(&buf[..n]);
                        if response.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                }
            }
            String::from_utf8_lossy(&response).to_string()
        });
        let outcome = wait_oauth_callback(listener, "st-1", 4_000, &cancel).unwrap();
        assert_eq!(outcome.code, "cb-code");
        let response = worker.join().unwrap();
        assert!(response.contains("200 OK"), "unexpected response: {response}");

        // A mismatched state fails the wait with a readable error.
        let (listener, _) = bind_oauth_callback_listener(0).unwrap();
        let addr = listener.local_addr().unwrap();
        let mismatch_worker = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            stream
                .write_all(b"GET /callback?code=bad&state=wrong HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
                .unwrap();
            let mut scratch = [0u8; 256];
            let _ = stream.read(&mut scratch);
        });
        let err = wait_oauth_callback(listener, "st-2", 2_000, &AtomicBool::new(false))
            .unwrap_err();
        assert!(err.contains("state 校验失败"), "unexpected error: {err}");
        mismatch_worker.join().unwrap();

        // Cancel flag aborts immediately.
        let (listener, _) = bind_oauth_callback_listener(0).unwrap();
        let err = wait_oauth_callback(listener, "s", 2_000, &AtomicBool::new(true)).unwrap_err();
        assert!(err.contains("取消"));

        // Timeout produces guidance about manual paste.
        let (listener, _) = bind_oauth_callback_listener(0).unwrap();
        let err = wait_oauth_callback(listener, "s", 100, &AtomicBool::new(false)).unwrap_err();
        assert!(err.contains("超时"));
        assert!(err.contains("手动粘贴"));

        // Invalid browser URLs are rejected without spawning anything.
        assert!(open_url_in_browser("file:///etc/passwd").is_err());
        drop(hold);
    }
}
