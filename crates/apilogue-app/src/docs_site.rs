//! MOCK-06: tiny loopback static HTTP server for the published local docs site.

use apilogue_storage::DocCommentData;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HEADER_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 64 * 1024;

/// A loopback-only HTTP server that serves the generated documentation site.
pub struct DocsSiteServer {
    addr: SocketAddr,
    scheme: &'static str,
    cert_der: Option<Vec<u8>>,
    html: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

fn build_tls_config() -> Result<(Arc<rustls::ServerConfig>, Vec<u8>), String> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut ca_params = rcgen::CertificateParams::new(Vec::new())
        .map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::CrlSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca_key = rcgen::KeyPair::generate().map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, ca_key)
        .map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    let ca_der = ca.der().to_vec();
    let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()])
        .map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::KeyEncipherment,
    ];
    params
        .subject_alt_names
        .push(rcgen::SanType::IpAddress(std::net::IpAddr::V4(
            std::net::Ipv4Addr::LOCALHOST,
        )));
    let key = rcgen::KeyPair::generate().map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    let cert = params
        .signed_by(&key, &ca)
        .map_err(|e| format!("生成文档站自签证书失败：{e}"))?;
    let cert_der = cert.der().to_vec();
    let key_der = PrivatePkcs8KeyDer::from(key.serialize_der());
    let mut config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert_der)],
            PrivateKeyDer::Pkcs8(key_der),
        )
        .map_err(|e| format!("配置文档站 HTTPS 失败：{e}"))?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok((Arc::new(config), ca_der))
}

impl DocsSiteServer {
    pub fn start(html: String) -> Result<Self, String> {
        Self::start_on_port(html, 0, None)
    }

    /// Start on `127.0.0.1:<port>` (`0` = auto-assign). When `comment_tx` is
    /// provided, `POST /api/comments` parses JSON comment submissions and sends
    /// them to the App so they are persisted and rendered into the site.
    pub fn start_on_port(
        html: String,
        port: u16,
        comment_tx: Option<Sender<DocCommentData>>,
    ) -> Result<Self, String> {
        Self::start_on_port_with_tls(html, port, comment_tx, false)
    }

    pub fn start_on_port_with_tls(
        html: String,
        port: u16,
        comment_tx: Option<Sender<DocCommentData>>,
        use_tls: bool,
    ) -> Result<Self, String> {
        let (tls_config, cert_der, scheme) = if use_tls {
            let (config, cert_der) = build_tls_config()?;
            (Some(config), Some(cert_der), "https")
        } else {
            (None, None, "http")
        };
        let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| {
            if port == 0 {
                format!("绑定本地文档站端口失败：{e}")
            } else {
                format!("绑定本地文档站端口 127.0.0.1:{port} 失败：{e}")
            }
        })?;
        let addr = listener
            .local_addr()
            .map_err(|e| format!("读取本地文档站地址失败：{e}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("配置本地文档站失败：{e}"))?;
        let html = Arc::new(Mutex::new(html));
        let stop = Arc::new(AtomicBool::new(false));
        let html_for_thread = html.clone();
        let stop_for_thread = stop.clone();
        let handle = thread::spawn(move || {
            while !stop_for_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                        let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                        if let Some(config) = tls_config.as_ref() {
                            let Ok(connection) = rustls::ServerConnection::new(config.clone())
                            else {
                                continue;
                            };
                            let mut tls = rustls::StreamOwned::new(connection, stream);
                            let _ = handle_client(
                                &mut tls,
                                &html_for_thread,
                                comment_tx.as_ref(),
                            );
                            let _ = tls.conn.send_close_notify();
                            let _ = tls.flush();
                            let _ = tls.sock.shutdown(std::net::Shutdown::Write);
                        } else {
                            let _ = handle_client(
                                &mut stream,
                                &html_for_thread,
                                comment_tx.as_ref(),
                            );
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            scheme,
            cert_der,
            html,
            stop,
            handle: Some(handle),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn base_url(&self) -> String {
        format!("{}://{}", self.scheme, self.addr)
    }

    pub fn certificate_der(&self) -> Option<&[u8]> {
        self.cert_der.as_deref()
    }

    pub fn update_html(&self, html: String) {
        if let Ok(mut guard) = self.html.lock() {
            *guard = html;
        }
    }

    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for DocsSiteServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn write_response<W: Write>(
    stream: &mut W,
    status: &str,
    content_type: &str,
    body: &str,
    head_only: bool,
) {
    let response_head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(response_head.as_bytes());
    if !head_only {
        let _ = stream.write_all(body.as_bytes());
    }
    let _ = stream.flush();
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|index| index + 4)
}

fn header_value<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then_some(value.trim())
    })
}

fn read_http_request<R: Read>(
    stream: &mut R,
) -> std::io::Result<Option<(String, Vec<u8>)>> {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(end) = find_header_end(&raw) {
            break end;
        }
        if raw.len() > MAX_HEADER_BYTES {
            return Ok(None);
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(None),
            Ok(read) => raw.extend_from_slice(&chunk[..read]),
            Err(err)
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(None);
            }
            Err(err) => return Err(err),
        }
    };
    let headers = String::from_utf8_lossy(&raw[..header_end]).to_string();
    let content_length = header_value(&headers, "content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = raw[header_end..].to_vec();
    if content_length <= MAX_BODY_BYTES {
        while body.len() < content_length {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    body.extend_from_slice(&chunk[..read]);
                    if body.len() >= MAX_BODY_BYTES {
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
                Err(err) => return Err(err),
            }
        }
        body.truncate(content_length.min(body.len()));
    } else {
        body.clear();
    }
    Ok(Some((headers, body)))
}

static WEB_COMMENT_COUNTER: AtomicU64 = AtomicU64::new(1);

fn handle_comment_submission<W: Write>(
    stream: &mut W,
    body: &[u8],
    comment_tx: Option<&Sender<DocCommentData>>,
) {
    let Some(comment_tx) = comment_tx else {
        write_response(
            stream,
            "503 Service Unavailable",
            "application/json; charset=utf-8",
            "{\"ok\":false,\"error\":\"评论提交未启用\"}",
            false,
        );
        return;
    };
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        write_response(
            stream,
            "400 Bad Request",
            "application/json; charset=utf-8",
            "{\"ok\":false,\"error\":\"评论 JSON 无效\"}",
            false,
        );
        return;
    };
    let collection_id = value
        .get("collection_id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let content = value
        .get("content")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if collection_id.is_empty() || content.is_empty() {
        write_response(
            stream,
            "400 Bad Request",
            "application/json; charset=utf-8",
            "{\"ok\":false,\"error\":\"缺少集合或评论内容\"}",
            false,
        );
        return;
    }
    if content.chars().count() > 4000 {
        write_response(
            stream,
            "400 Bad Request",
            "application/json; charset=utf-8",
            "{\"ok\":false,\"error\":\"评论内容过长（最多 4000 字符）\"}",
            false,
        );
        return;
    }
    let target_kind = match value
        .get("target_kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("collection")
    {
        kind @ ("collection" | "folder" | "request") => kind.to_string(),
        _ => "collection".to_string(),
    };
    let target_id = value
        .get("target_id")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or(collection_id);
    let author = value
        .get("author")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .chars()
        .take(80)
        .collect::<String>();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let sequence = WEB_COMMENT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let id = format!("doccmt-web-{now_ms}-{sequence}");
    let comment = DocCommentData {
        id: id.clone(),
        collection_id: collection_id.to_string(),
        target_kind,
        target_id: target_id.to_string(),
        author,
        content: content.to_string(),
        created_at_ms: now_ms,
        resolved: false,
    };
    if comment_tx.send(comment).is_err() {
        write_response(
            stream,
            "503 Service Unavailable",
            "application/json; charset=utf-8",
            "{\"ok\":false,\"error\":\"文档站已停止接收评论\"}",
            false,
        );
        return;
    }
    write_response(
        stream,
        "201 Created",
        "application/json; charset=utf-8",
        &format!("{{\"ok\":true,\"id\":\"{id}\"}}"),
        false,
    );
}

fn handle_client<S: Read + Write>(
    stream: &mut S,
    html: &Mutex<String>,
    comment_tx: Option<&Sender<DocCommentData>>,
) -> std::io::Result<()> {
    let Some((request, body)) = read_http_request(stream)? else {
        write_response(stream, "400 Bad Request", "text/plain; charset=utf-8", "bad request", false);
        return Ok(());
    };
    let mut lines = request.lines();
    let Some(request_line) = lines.next() else {
        write_response(stream, "400 Bad Request", "text/plain; charset=utf-8", "bad request", false);
        return Ok(());
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");
    let path = raw_target.split('?').next().unwrap_or("/");
    let head_only = method == "HEAD";
    if method == "POST" && path == "/api/comments" {
        if header_value(&request, "content-length")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(0)
            > MAX_BODY_BYTES
        {
            write_response(
                stream,
                "413 Payload Too Large",
                "application/json; charset=utf-8",
                "{\"ok\":false,\"error\":\"评论请求过大\"}",
                false,
            );
            return Ok(());
        }
        handle_comment_submission(stream, &body, comment_tx);
        return Ok(());
    }
    if method != "GET" && method != "HEAD" {
        write_response(stream, "405 Method Not Allowed", "text/plain; charset=utf-8", "method not allowed", false);
        return Ok(());
    }
    match path {
        "/" | "/index.html" => {
            let body = match html.lock() {
                Ok(guard) => guard.clone(),
                Err(poison) => poison.into_inner().clone(),
            };
            write_response(stream, "200 OK", "text/html; charset=utf-8", &body, head_only);
        }
        "/health" => {
            let body = "{\"status\":\"ok\"}";
            write_response(stream, "200 OK", "application/json; charset=utf-8", body, head_only);
        }
        "/favicon.ico" => {
            write_response(stream, "204 No Content", "image/x-icon", "", true);
        }
        _ => {
            write_response(stream, "404 Not Found", "text/plain; charset=utf-8", "not found", head_only);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn get(addr: SocketAddr, request: &str) -> String {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    }

    #[test]
    fn docs_site_server_serves_html_updates_and_shuts_down() {
        let (comment_tx, comment_rx) = std::sync::mpsc::channel();
        let mut server = DocsSiteServer::start_on_port(
            "<h1>Apilogue Docs</h1>".into(),
            0,
            Some(comment_tx),
        )
        .unwrap();
        let addr = server.local_addr();
        assert!(server.base_url().starts_with("http://127.0.0.1:"));
        let response = get(addr, "GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(response.starts_with("HTTP/1.1 200 OK"));
        assert!(response.contains("Content-Type: text/html; charset=utf-8"));
        assert!(response.contains("<h1>Apilogue Docs</h1>"));
        let head = get(addr, "HEAD /index.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(head.starts_with("HTTP/1.1 200 OK"));
        assert!(!head.contains("<h1>Apilogue Docs</h1>"));
        let missing = get(addr, "GET /nope HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(missing.starts_with("HTTP/1.1 404 Not Found"));
        let post = get(addr, "POST / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(post.starts_with("HTTP/1.1 405 Method Not Allowed"));

        let body = r#"{"collection_id":"col-1","target_kind":"folder","target_id":"f-1","author":"访客","content":"浏览器评论"}"#;
        let request = format!(
            "POST /api/comments HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let submitted = get(addr, &request);
        assert!(submitted.starts_with("HTTP/1.1 201 Created"), "{submitted}");
        let comment = comment_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("comment submission");
        assert_eq!(comment.collection_id, "col-1");
        assert_eq!(comment.target_kind, "folder");
        assert_eq!(comment.target_id, "f-1");
        assert_eq!(comment.author, "访客");
        assert_eq!(comment.content, "浏览器评论");
        let bad_body = r#"{"collection_id":"col-1","content":" "}"#;
        let bad_request = format!(
            "POST /api/comments HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_body}",
            bad_body.len()
        );
        let bad = get(addr, &bad_request);
        assert!(bad.starts_with("HTTP/1.1 400 Bad Request"), "{bad}");

        server.update_html("<h1>Apilogue Docs v2</h1>".into());
        let updated = get(addr, "GET /?refresh=1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        assert!(updated.contains("<h1>Apilogue Docs v2</h1>"));
        server.shutdown();
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_err());

        let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = occupied.local_addr().unwrap().port();
        let err = DocsSiteServer::start_on_port("x".into(), port, None).err().unwrap();
        assert!(err.contains(&port.to_string()), "{err}");
    }

    #[test]
    fn docs_site_https_server_serves_html_with_self_signed_cert() {
        use rustls::pki_types::{CertificateDer, ServerName};
        let (comment_tx, comment_rx) = std::sync::mpsc::channel();
        let mut server = DocsSiteServer::start_on_port_with_tls(
            "<h1>Secure Apilogue Docs</h1>".into(),
            0,
            Some(comment_tx),
            true,
        )
        .unwrap();
        let addr = server.local_addr();
        assert!(server.base_url().starts_with("https://127.0.0.1:"));
        let cert_der = server.certificate_der().expect("self-signed cert").to_vec();
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut roots = rustls::RootCertStore::empty();
        roots
            .add(CertificateDer::from(cert_der))
            .expect("add root cert");
        let config = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let tcp = TcpStream::connect(addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        tcp.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
        let connection = rustls::ClientConnection::new(
            config,
            ServerName::try_from("localhost").unwrap(),
        )
        .unwrap();
        let mut tls = rustls::StreamOwned::new(connection, tcp);
        tls.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        tls.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("<h1>Secure Apilogue Docs</h1>"));

        let tcp = TcpStream::connect(addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        tcp.set_write_timeout(Some(Duration::from_secs(2))).unwrap();
        let connection = rustls::ClientConnection::new(
            Arc::new(
                rustls::ClientConfig::builder()
                    .with_root_certificates({
                        let mut roots = rustls::RootCertStore::empty();
                        roots
                            .add(CertificateDer::from(
                                server.certificate_der().unwrap().to_vec(),
                            ))
                            .unwrap();
                        roots
                    })
                    .with_no_client_auth(),
            ),
            ServerName::try_from("localhost").unwrap(),
        )
        .unwrap();
        let mut tls = rustls::StreamOwned::new(connection, tcp);
        let body = r#"{"collection_id":"col-1","target_kind":"collection","target_id":"col-1","author":"TLS","content":"安全评论"}"#;
        let request = format!(
            "POST /api/comments HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        tls.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        tls.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 201 Created"), "{response}");
        let comment = comment_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("TLS comment submission");
        assert_eq!(comment.content, "安全评论");
        server.shutdown();
    }
}
