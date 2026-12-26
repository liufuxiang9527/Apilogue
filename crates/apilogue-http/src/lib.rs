//! HTTP transport for Apilogue: execute a prepared request and return a decoded response.
//!
//! Uses `reqwest` blocking client internally so it can run on GPUI's background
//! executor without needing a Tokio reactor on the UI thread.

use apilogue_core::PreparedRequest;
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::redirect::Policy;
use std::fmt;
use std::sync::OnceLock;
use std::time::Instant;

const MAX_REDIRECTS: usize = 10;

#[derive(Clone, Debug)]
pub struct HttpResponseData {
    pub status: u16,
    pub status_text: String,
    pub http_version: String,
    pub elapsed_ms: u128,
    /// Size of the (decompressed) body in bytes.
    pub body_bytes_len: usize,
    pub headers: Vec<(String, String)>,
    pub body_text: String,
    /// Raw (decompressed) response body bytes, kept for binary previews (RES-04).
    pub body_bytes: Vec<u8>,
    /// Charset actually used to decode `body_text`, e.g. `UTF-8` or `GBK`.
    pub charset: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    RequestBuild(String),
    InvalidHeader { name: String, reason: String },
    Timeout(String),
    Connect(String),
    Tls(String),
    Redirect(String),
    Body(String),
    Request(String),
    Other(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::RequestBuild(d) => write!(f, "无法构造请求：{d}"),
            HttpError::InvalidHeader { name, reason } => {
                write!(f, "Header `{name}` 无效：{reason}")
            }
            HttpError::Timeout(d) => write!(f, "请求超时：{d}"),
            HttpError::Connect(d) => write!(f, "无法连接到服务器：{d}"),
            HttpError::Tls(d) => write!(f, "TLS / 证书校验失败：{d}"),
            HttpError::Redirect(d) => write!(f, "重定向次数过多或重定向失败：{d}"),
            HttpError::Body(d) => write!(f, "读取响应内容失败：{d}"),
            HttpError::Request(d) => write!(f, "请求发送失败：{d}"),
            HttpError::Other(d) => write!(f, "请求失败：{d}"),
        }
    }
}

impl std::error::Error for HttpError {}

fn client(follow_redirects: bool) -> &'static Client {
    static FOLLOW: OnceLock<Client> = OnceLock::new();
    static NO_FOLLOW: OnceLock<Client> = OnceLock::new();
    let slot = if follow_redirects { &FOLLOW } else { &NO_FOLLOW };
    slot.get_or_init(|| {
        Client::builder()
            .redirect(if follow_redirects {
                Policy::limited(MAX_REDIRECTS)
            } else {
                Policy::none()
            })
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("failed to build HTTP client")
    })
}

/// Execute the request and decode the response body using the charset from
/// `Content-Type` (falling back to UTF-8 / BOM sniffing).
pub fn send(req: &PreparedRequest) -> Result<HttpResponseData, HttpError> {
    let method = reqwest::Method::from_bytes(req.method.as_str().as_bytes())
        .map_err(|e| HttpError::RequestBuild(e.to_string()))?;

    let mut headers = HeaderMap::new();
    for (name, value) in &req.headers {
        let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|e| {
            HttpError::InvalidHeader {
                name: name.clone(),
                reason: e.to_string(),
            }
        })?;
        let header_value =
            HeaderValue::from_bytes(value.as_bytes()).map_err(|e| HttpError::InvalidHeader {
                name: name.clone(),
                reason: e.to_string(),
            })?;
        headers.append(header_name, header_value);
    }

    let mut builder = client(req.follow_redirects)
        .request(method, &req.url)
        .headers(headers)
        .timeout(req.timeout);
    if let Some(body) = &req.body {
        builder = builder.body(body.clone());
    }

    let started = Instant::now();
    let response = builder.send().map_err(map_reqwest_error)?;
    let status = response.status();
    let status_text = status.canonical_reason().unwrap_or("").to_string();
    let http_version = version_str(response.version());
    let response_headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                v.to_str().unwrap_or("<binary>").to_string(),
            )
        })
        .collect();
    let charset_label = response_headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .and_then(|(_, v)| parse_charset(v));

    let bytes = response.bytes().map_err(map_body_error)?;
    let elapsed_ms = started.elapsed().as_millis();
    let (body_text, charset) = decode_body(&bytes, charset_label.as_deref());

    Ok(HttpResponseData {
        status: status.as_u16(),
        status_text,
        http_version,
        elapsed_ms,
        body_bytes_len: bytes.len(),
        headers: response_headers,
        body_text,
        body_bytes: bytes.to_vec(),
        charset,
    })
}

fn version_str(v: http::Version) -> String {
    match v {
        http::Version::HTTP_09 => "HTTP/0.9",
        http::Version::HTTP_10 => "HTTP/1.0",
        http::Version::HTTP_11 => "HTTP/1.1",
        http::Version::HTTP_2 => "HTTP/2",
        http::Version::HTTP_3 => "HTTP/3",
        _ => "HTTP",
    }
    .to_string()
}

fn map_reqwest_error(e: reqwest::Error) -> HttpError {
    let detail = e.to_string();
    if e.is_timeout() {
        HttpError::Timeout(detail)
    } else if e.is_redirect() {
        HttpError::Redirect(detail)
    } else if e.is_connect() {
        let lower = detail.to_ascii_lowercase();
        if lower.contains("certificate") || lower.contains("tls") || lower.contains("ssl") {
            HttpError::Tls(detail)
        } else {
            HttpError::Connect(detail)
        }
    } else if e.is_body() || e.is_decode() {
        HttpError::Body(detail)
    } else if e.is_request() {
        HttpError::Request(detail)
    } else {
        HttpError::Other(detail)
    }
}

fn map_body_error(e: reqwest::Error) -> HttpError {
    if e.is_timeout() {
        HttpError::Timeout(e.to_string())
    } else {
        HttpError::Body(e.to_string())
    }
}

/// Extract the charset label from a `Content-Type` header value.
fn parse_charset(content_type: &str) -> Option<String> {
    content_type.split(';').skip(1).find_map(|part| {
        let part = part.trim();
        let (key, value) = part.split_once('=')?;
        if key.trim().eq_ignore_ascii_case("charset") {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        } else {
            None
        }
    })
}

fn decode_body(bytes: &[u8], charset_label: Option<&str>) -> (String, String) {
    if let Some(label) = charset_label {
        if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
            let (decoded, used, _) = encoding.decode(bytes);
            return (decoded.into_owned(), used.name().to_string());
        }
    }
    let (decoded, used, _) = encoding_rs::UTF_8.decode(bytes);
    (decoded.into_owned(), used.name().to_string())
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use apilogue_core::Method;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[derive(Debug)]
    struct Captured {
        method: String,
        target: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl Captured {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }
    }

    fn read_request(stream: &mut TcpStream) -> Captured {
        let mut buf: Vec<u8> = Vec::new();
        let mut tmp = [0u8; 1024];
        let header_end;
        loop {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                header_end = buf.len();
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
                header_end = pos + 4;
                break;
            }
        }
        let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
        let mut lines = head.split("\r\n");
        let first = lines.next().unwrap_or("");
        let mut parts = first.split(' ');
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let mut headers = Vec::new();
        let mut content_length = 0usize;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                let k = k.trim().to_string();
                let v = v.trim().to_string();
                if k.eq_ignore_ascii_case("content-length") {
                    content_length = v.parse().unwrap_or(0);
                }
                headers.push((k, v));
            }
        }
        let mut body = buf[header_end.min(buf.len())..].to_vec();
        while body.len() < content_length {
            let n = stream.read(&mut tmp).unwrap_or(0);
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(content_length);
        Captured {
            method,
            target,
            headers,
            body,
        }
    }

    fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    /// Start a one-shot local HTTP server, returning its base URL and a receiver
    /// with the captured request.
    fn one_shot_server(
        response: Vec<u8>,
    ) -> (String, mpsc::Receiver<Captured>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let captured = read_request(&mut stream);
                let _ = tx.send(captured);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), rx, handle)
    }

    fn raw_response(status_line: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut out = format!("{status_line}\r\n");
        for (k, v) in headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str(&format!("Content-Length: {}\r\nConnection: close\r\n\r\n", body.len()));
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn base_request(method: Method, url: String) -> PreparedRequest {
        PreparedRequest {
            method,
            url,
            headers: vec![("Accept".into(), "application/json".into())],
            body: None,
            timeout: Duration::from_secs(5),
            follow_redirects: true,
        }
    }

    #[test]
    fn redirects_are_followed_by_default() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut targets = Vec::new();
            for response in [
                raw_response("HTTP/1.1 302 Found", &[("Location", "/final")], b""),
                raw_response(
                    "HTTP/1.1 200 OK",
                    &[("Content-Type", "text/plain")],
                    b"done",
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let captured = read_request(&mut stream);
                targets.push(captured.target);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
            targets
        });

        let res = send(&base_request(Method::Get, format!("http://{addr}/start"))).unwrap();
        let targets = handle.join().unwrap();
        assert_eq!(targets, vec!["/start".to_string(), "/final".to_string()]);
        assert_eq!(res.status, 200);
        assert_eq!(res.body_text, "done");
    }

    #[test]
    fn redirects_can_be_disabled() {
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 302 Found",
            &[("Location", "/final")],
            b"",
        ));
        let mut req = base_request(Method::Get, format!("{base}/start"));
        req.follow_redirects = false;
        let res = send(&req).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.status, 302);
        assert_eq!(res.status_text, "Found");
        assert!(res
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("location") && v == "/final"));
    }

    #[test]
    fn get_json_success_returns_decoded_response() {
        let body = br#"{"ok":true,"name":"Apilogue"}"#;
        let (base, rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 200 OK",
            &[
                ("Content-Type", "application/json; charset=utf-8"),
                ("X-Test", "hello"),
                ("Set-Cookie", "sid=abc; Path=/"),
            ],
            body,
        ));

        let req = base_request(Method::Get, format!("{base}/v1/users?page=2"));
        let res = send(&req).expect("request should succeed");
        let captured = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        handle.join().unwrap();

        assert_eq!(captured.method, "GET");
        assert_eq!(captured.target, "/v1/users?page=2");
        assert_eq!(captured.header("accept"), Some("application/json"));
        assert_eq!(res.status, 200);
        assert_eq!(res.status_text, "OK");
        assert_eq!(res.http_version, "HTTP/1.1");
        assert_eq!(res.body_text, r#"{"ok":true,"name":"Apilogue"}"#);
        assert_eq!(res.body_bytes_len, body.len());
        assert!(res.charset.eq_ignore_ascii_case("utf-8"));
        assert!(res.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("x-test") && v == "hello"));
        assert!(res.headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("set-cookie") && v == "sid=abc; Path=/"));
        assert!(res.elapsed_ms < 5_000);
    }

    #[test]
    fn post_sends_headers_and_json_body_and_decodes_gbk() {
        let (gbk, _, _) = encoding_rs::GBK.encode("创建成功");
        let response = raw_response(
            "HTTP/1.1 201 Created",
            &[("Content-Type", "text/plain; charset=gbk")],
            &gbk,
        );
        let (base, rx, handle) = one_shot_server(response);

        let mut req = base_request(Method::Post, format!("{base}/v1/users"));
        req.headers.push(("Content-Type".into(), "application/json".into()));
        req.headers.push(("X-Tenant-Id".into(), "acme-labs".into()));
        req.body = Some(r#"{"name":"林知夏"}"#.as_bytes().to_vec());

        let res = send(&req).expect("request should succeed");
        let captured = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        handle.join().unwrap();

        assert_eq!(captured.method, "POST");
        assert_eq!(captured.header("content-type"), Some("application/json"));
        assert_eq!(captured.header("x-tenant-id"), Some("acme-labs"));
        assert_eq!(String::from_utf8(captured.body).unwrap(), r#"{"name":"林知夏"}"#);

        assert_eq!(res.status, 201);
        assert_eq!(res.status_text, "Created");
        assert_eq!(res.body_text, "创建成功");
        assert!(res.charset.eq_ignore_ascii_case("gbk"), "charset={}", res.charset);
    }

    #[test]
    fn non_2xx_status_is_still_a_successful_http_exchange() {
        let (base, _rx, handle) = one_shot_server(raw_response(
            "HTTP/1.1 404 Not Found",
            &[("Content-Type", "text/plain")],
            b"missing",
        ));
        let res = send(&base_request(Method::Get, format!("{base}/nope"))).unwrap();
        let _ = _rx.recv_timeout(Duration::from_secs(2));
        handle.join().unwrap();
        assert_eq!(res.status, 404);
        assert_eq!(res.status_text, "Not Found");
        assert_eq!(res.body_text, "missing");
    }

    #[test]
    fn timeout_is_reported() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            if let Ok((_stream, _)) = listener.accept() {
                thread::sleep(Duration::from_millis(700));
            }
        });

        let mut req = base_request(Method::Get, format!("http://{addr}/slow"));
        req.timeout = Duration::from_millis(150);
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Timeout(_)), "got {err:?}");
        assert!(err.to_string().contains("超时"));
        handle.join().unwrap();
    }

    #[test]
    fn connection_refused_is_connect_error() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let req = base_request(Method::Get, format!("http://{addr}/"));
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::Connect(_)), "got {err:?}");
    }

    #[test]
    fn charset_parser_handles_quotes_and_case() {
        assert_eq!(parse_charset("text/html; Charset=\"GBK\""), Some("GBK".into()));
        assert_eq!(parse_charset("application/json"), None);
        assert_eq!(parse_charset("text/plain; charset="), None);
    }

    #[test]
    fn invalid_header_value_is_rejected() {
        let mut req = base_request(Method::Get, "http://127.0.0.1:1/".into());
        req.headers.push(("X-Bad".into(), "line\nbreak".into()));
        let err = send(&req).unwrap_err();
        assert!(matches!(err, HttpError::InvalidHeader { .. }), "got {err:?}");
    }
}
