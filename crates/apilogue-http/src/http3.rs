//! PRO-03: optional HTTP/3 (QUIC) transport built on `quinn` + `h3`.
//!
//! Supports HTTPS/QUIC requests (GET / POST / arbitrary methods), request
//! bodies (including streaming file / multipart uploads with progress
//! and cancellation), custom CA, TLS verification toggle, PEM client
//! certificates, redirects, Cookie hop handling, gzip/deflate/br/zstd response
//! decompression and the same response charset / size limits as the HTTP/1.1 /
//! HTTP/2 path. HTTP/3 proxies are not supported.
#![allow(deprecated)]

use super::*;
use bytes::{Buf, Bytes};
use std::io::Read;
use rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use std::net::{IpAddr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct NoCertificateVerification;

impl ServerCertVerifier for NoCertificateVerification {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn pem_der_blocks(text: &str, label: &str) -> Result<Vec<Vec<u8>>, String> {
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(&begin) {
        let after = &rest[start + begin.len()..];
        let Some(end_rel) = after.find(&end) else {
            return Err(format!("{label} PEM 块未闭合"));
        };
        let compact: String = after[..end_rel]
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .collect();
        let der = base64::engine::general_purpose::STANDARD
            .decode(compact.as_bytes())
            .map_err(|err| format!("{label} Base64 解码失败：{err}"))?;
        out.push(der);
        rest = &after[end_rel + end.len()..];
    }
    Ok(out)
}

fn build_tls_config(req: &PreparedRequest) -> Result<rustls::ClientConfig, HttpError> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = rustls::ClientConfig::builder();
    let builder = if req.verify_tls {
        let mut roots = rustls::RootCertStore::empty();
        let native = rustls_native_certs::load_native_certs();
        for cert in native.certs {
            let _ = roots.add(cert);
        }
        if let Some(path) = non_empty_trimmed(&req.ca_cert_path) {
            let text = std::fs::read_to_string(path).map_err(|err| {
                HttpError::RequestBuild(format!("无法读取自定义 CA 证书 `{path}`：{err}"))
            })?;
            let blocks = pem_der_blocks(&text, "CERTIFICATE").map_err(|err| {
                HttpError::RequestBuild(format!("自定义 CA 证书 `{path}` 无效：{err}"))
            })?;
            if blocks.is_empty() {
                return Err(HttpError::RequestBuild(format!(
                    "自定义 CA 证书 `{path}` 中未找到 CERTIFICATE 块"
                )));
            }
            for der in blocks {
                roots.add(CertificateDer::from(der)).map_err(|err| {
                    HttpError::RequestBuild(format!(
                        "自定义 CA 证书 `{path}` 无法加入信任库：{err}"
                    ))
                })?;
            }
        }
        builder.with_root_certificates(roots)
    } else {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(NoCertificateVerification))
    };
    let mut config = if let Some(path) = non_empty_trimmed(&req.client_cert_path) {
        let bytes = std::fs::read(path).map_err(|err| {
            HttpError::RequestBuild(format!("无法读取客户端证书 `{path}`：{err}"))
        })?;
        let ext = std::path::Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "p12" || ext == "pfx" {
            return Err(HttpError::RequestBuild(format!(
                "HTTP/3 暂不支持 PKCS#12 客户端证书 `{path}`；请使用 PEM（CERTIFICATE + PKCS#8 PRIVATE KEY）"
            )));
        }
        let text = String::from_utf8(bytes).map_err(|_| {
            HttpError::RequestBuild(format!("客户端 PEM 证书 `{path}` 不是有效 UTF-8 文本"))
        })?;
        let certs = pem_der_blocks(&text, "CERTIFICATE")
            .map_err(|err| HttpError::RequestBuild(format!("客户端证书 `{path}` 无效：{err}")))?;
        if certs.is_empty() {
            return Err(HttpError::RequestBuild(format!(
                "客户端证书 `{path}` 中未找到 CERTIFICATE 块"
            )));
        }
        let keys = pem_der_blocks(&text, "PRIVATE KEY")
            .map_err(|err| HttpError::RequestBuild(format!("客户端证书 `{path}` 无效：{err}")))?;
        if keys.is_empty() {
            return Err(HttpError::RequestBuild(format!(
                "客户端证书 `{path}` 中未找到 PKCS#8 PRIVATE KEY 块（-----BEGIN PRIVATE KEY-----）"
            )));
        }
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(keys[0].clone()));
        let cert_chain: Vec<CertificateDer<'static>> =
            certs.into_iter().map(CertificateDer::from).collect();
        builder
            .with_client_auth_cert(cert_chain, key)
            .map_err(|err| {
                HttpError::RequestBuild(format!(
                    "HTTP/3 客户端证书 `{path}` 无效（需要 PKCS#8 私钥）：{err}"
                ))
            })?
    } else {
        builder.with_no_client_auth()
    };
    config.alpn_protocols = vec![b"h3".to_vec()];
    Ok(config)
}

fn is_forbidden_h3_header(name: &str) -> bool {
    matches!(
        name,
        "connection"
            | "keep-alive"
            | "proxy-connection"
            | "transfer-encoding"
            | "upgrade"
            | "host"
    )
}

fn sanitize_h3_headers(headers: &HeaderMap) -> HeaderMap {
    let mut out = HeaderMap::new();
    for (name, value) in headers.iter() {
        if is_forbidden_h3_header(name.as_str()) {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    out
}

fn timeout_error(req: &PreparedRequest) -> HttpError {
    HttpError::Timeout(format!(
        "在 {} ms 内未完成 HTTP/3 请求",
        req.timeout.as_millis()
    ))
}

pub(crate) fn send_http3(
    req: &PreparedRequest,
    max_body_bytes: usize,
    control: Option<UploadControl>,
) -> Result<HttpResponseData, HttpError> {
    if control
        .as_ref()
        .is_some_and(|control| control.is_cancelled())
    {
        return Err(HttpError::Cancelled);
    }
    let initial_url = reqwest::Url::parse(&req.url)
        .map_err(|err| HttpError::RequestBuild(format!("URL 无效：{err}")))?;
    if initial_url.scheme() != "https" {
        return Err(HttpError::RequestBuild(format!(
            "HTTP/3 基于 QUIC + TLS，仅支持 https:// URL（收到 {}://）",
            initial_url.scheme()
        )));
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| HttpError::Other(format!("无法初始化 HTTP/3 运行时：{err}")))?;
    let deadline = req.timeout.max(Duration::from_millis(1));
    match runtime.block_on(async {
        tokio::time::timeout(
            deadline,
            send_http3_async(req, initial_url, max_body_bytes, control),
        )
        .await
    }) {
        Err(_) => Err(timeout_error(req)),
        Ok(result) => result,
    }
}

async fn send_http3_async(
    req: &PreparedRequest,
    initial_url: reqwest::Url,
    max_body_bytes: usize,
    control: Option<UploadControl>,
) -> Result<HttpResponseData, HttpError> {
    let tls_config = build_tls_config(req)?;
    let quic_crypto = quinn::crypto::rustls::QuicClientConfig::try_from(tls_config)
        .map_err(|err| HttpError::Tls(format!("无法初始化 HTTP/3 TLS 配置：{err}")))?;
    let client_config = quinn::ClientConfig::new(Arc::new(quic_crypto));
    let started = Instant::now();
    let mut current_url = initial_url;
    let mut method = req.method.as_str().to_string();
    let mut body = req.body.clone();
    let mut stream_body = req.stream_body.clone();
    let mut headers = header_map(&req.headers)?;
    if !headers.contains_key(http::header::ACCEPT_ENCODING) {
        headers.insert(
            http::header::ACCEPT_ENCODING,
            HeaderValue::from_static("gzip, deflate, br, zstd"),
        );
    }
    let max_redirects = req.max_redirects.max(1);
    let mut redirects: Vec<RedirectHop> = Vec::new();
    let mut redirect_security_note: Option<String> = None;
    let mut set_cookies: Vec<SetCookieRecord> = Vec::new();
    let mut hop_cookies: Vec<apilogue_core::Cookie> = Vec::new();
    type H3Client = h3::client::SendRequest<h3_quinn::OpenStreams, Bytes>;
    let mut h3_conn: Option<(
        String,
        quinn::Endpoint,
        tokio::task::JoinHandle<()>,
        H3Client,
    )> = None;

    loop {
        if started.elapsed() >= req.timeout {
            return Err(timeout_error(req));
        }
        let hop_start = Instant::now();
        if current_url.scheme() != "https" {
            return Err(HttpError::RequestBuild(
                "HTTP/3 仅支持 https:// 地址".into(),
            ));
        }
        let host = current_url
            .host_str()
            .ok_or_else(|| HttpError::RequestBuild("HTTP/3 URL 缺少主机名".into()))?
            .to_string();
        let host_for_sni = host.trim_start_matches('[').trim_end_matches(']').to_string();
        let port = current_url.port().unwrap_or(443);
        let origin = format!("{host_for_sni}:{port}");
        let reuse = h3_conn
            .as_ref()
            .is_some_and(|(cached_origin, _, _, _)| *cached_origin == origin);
        if !reuse {
            if let Some((_, endpoint, drive, _)) = h3_conn.take() {
                drive.abort();
                endpoint.close(quinn::VarInt::from_u32(0), b"");
            }
            let addrs: Vec<SocketAddr> = (host_for_sni.as_str(), port)
                .to_socket_addrs()
                .map_err(|err| HttpError::Connect(format!("无法解析主机 `{host}`：{err}")))?
                .collect();
            let remote = *addrs
                .first()
                .ok_or_else(|| HttpError::Connect(format!("主机 `{host}` 没有可用地址")))?;
            let bind = if remote.is_ipv4() {
                SocketAddr::from(([0, 0, 0, 0], 0))
            } else {
                SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 0)
            };
            let mut endpoint = quinn::Endpoint::client(bind)
                .map_err(|err| HttpError::Connect(format!("无法创建 QUIC UDP 端点：{err}")))?;
            endpoint.set_default_client_config(client_config.clone());
            let connecting = endpoint
                .connect(remote, &host_for_sni)
                .map_err(|err| HttpError::Connect(format!("HTTP/3 连接失败：{err}")))?;
            let connection = connecting.await.map_err(|err| {
                HttpError::Connect(format!("HTTP/3 连接 `{host_for_sni}:{port}` 失败：{err}"))
            })?;
            let quinn_conn = h3_quinn::Connection::new(connection);
            let (mut driver, send_request) = h3::client::new(quinn_conn)
                .await
                .map_err(|err| HttpError::Other(format!("HTTP/3 连接初始化失败：{err}")))?;
            let drive = tokio::spawn(async move {
                let _ = driver.wait_idle().await;
            });
            h3_conn = Some((origin, endpoint, drive, send_request));
        }

        let uri: http::Uri = current_url
            .as_str()
            .parse()
            .map_err(|err| HttpError::RequestBuild(format!("HTTP/3 URI 无效：{err}")))?;
        let mut http_req = http::Request::builder()
            .method(method.as_str())
            .uri(uri)
            .body(())
            .map_err(|err| HttpError::RequestBuild(format!("HTTP/3 构造请求失败：{err}")))?;
        *http_req.headers_mut() = sanitize_h3_headers(&headers);
        let mut stream = {
            let (_, _, _, send_request) = h3_conn.as_mut().expect("HTTP/3 connection");
            send_request
                .send_request(http_req)
                .await
                .map_err(|err| HttpError::Request(format!("HTTP/3 发送请求失败：{err}")))?
        };
        if let Some(bytes) = &body {
            if !bytes.is_empty() {
                stream
                    .send_data(Bytes::copy_from_slice(bytes))
                    .await
                    .map_err(|err| HttpError::Request(format!("HTTP/3 发送请求体失败：{err}")))?;
            }
        } else if let Some(stream_body) = &stream_body {
            if let Some(control) = &control {
                if control.is_cancelled() {
                    return Err(HttpError::Cancelled);
                }
                control.reset();
            }
            for part in &stream_body.parts {
                match part {
                    apilogue_core::StreamPart::Bytes(bytes) => {
                        if let Some(control) = &control {
                            if control.is_cancelled() {
                                return Err(HttpError::Cancelled);
                            }
                        }
                        if !bytes.is_empty() {
                            stream
                                .send_data(Bytes::copy_from_slice(bytes))
                                .await
                                .map_err(|err| {
                                    HttpError::Request(format!("HTTP/3 发送请求体失败：{err}"))
                                })?;
                            if let Some(control) = &control {
                                control.add(bytes.len());
                            }
                        }
                    }
                    apilogue_core::StreamPart::File { path, len } => {
                        let mut file = std::fs::File::open(path).map_err(|err| {
                            HttpError::Request(format!(
                                "HTTP/3 无法打开上传文件 `{path}`：{err}"
                            ))
                        })?;
                        let mut remaining = *len;
                        let mut buffer = vec![0u8; 64 * 1024];
                        while remaining > 0 {
                            if let Some(control) = &control {
                                if control.is_cancelled() {
                                    return Err(HttpError::Cancelled);
                                }
                            }
                            let want = remaining.min(buffer.len() as u64) as usize;
                            let read = file.read(&mut buffer[..want]).map_err(|err| {
                                HttpError::Request(format!(
                                    "HTTP/3 读取上传文件 `{path}` 失败：{err}"
                                ))
                            })?;
                            if read == 0 {
                                break;
                            }
                            stream
                                .send_data(Bytes::copy_from_slice(&buffer[..read]))
                                .await
                                .map_err(|err| {
                                    HttpError::Request(format!("HTTP/3 发送请求体失败：{err}"))
                                })?;
                            if let Some(control) = &control {
                                control.add(read);
                            }
                            remaining -= read as u64;
                        }
                        if remaining > 0 {
                            return Err(HttpError::Request(format!(
                                "HTTP/3 上传文件 `{path}` 在发送前被截断（仍缺 {remaining} 字节）"
                            )));
                        }
                    }
                }
            }
        }
        stream
            .finish()
            .await
            .map_err(|err| HttpError::Request(format!("HTTP/3 结束请求失败：{err}")))?;
        let response = stream
            .recv_response()
            .await
            .map_err(|err| HttpError::Request(format!("HTTP/3 接收响应失败：{err}")))?;
        let ttfb = hop_start.elapsed();
        let status = response.status();
        let status_code = status.as_u16();
        let status_text = status.canonical_reason().unwrap_or("").to_string();
        let response_headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_string(),
                    value.to_str().unwrap_or("<binary>").to_string(),
                )
            })
            .collect();
        for (name, value) in &response_headers {
            if name.eq_ignore_ascii_case("set-cookie") {
                set_cookies.push(SetCookieRecord {
                    url: current_url.to_string(),
                    value: value.clone(),
                });
            }
        }
        let location = response_headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("location"))
            .map(|(_, value)| value.clone());
        absorb_hop_cookies(&mut hop_cookies, current_url.as_str(), &response_headers);

        if req.follow_redirects && is_redirect_status(status_code) {
            if let Some(location) = location {
                if redirects.len() >= max_redirects {
                    return Err(HttpError::Redirect(format!(
                        "超过最大重定向次数（{max_redirects}）"
                    )));
                }
                let base = current_url.clone();
                let target = base.join(&location).map_err(|err| {
                    HttpError::Redirect(format!("无效的 Location `{location}`：{err}"))
                })?;
                if !matches!(target.scheme(), "http" | "https") {
                    return Err(HttpError::Redirect(format!(
                        "拒绝重定向到不支持的协议 `{}`（仅允许 http / https）",
                        target.scheme()
                    )));
                }
                if target.scheme() != "https" {
                    return Err(HttpError::Redirect(
                        "HTTP/3 重定向目标必须使用 https://".into(),
                    ));
                }
                let target_url = target.to_string();
                if redirect_security_note.is_none() && is_local_or_private_host(&target) {
                    redirect_security_note = Some(format!(
                        "重定向目标为本地 / 内网地址：{target_url}（请注意 SSRF 风险）"
                    ));
                }
                let hop_ms = hop_start.elapsed().as_millis() as u64;
                redirects.push(RedirectHop {
                    status: status_code,
                    status_text: status_text.clone(),
                    location,
                    url: base.to_string(),
                    target_url: target_url.clone(),
                    elapsed_ms: hop_ms,
                });
                let current_method =
                    reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
                let next_method = redirect_method(&current_method, status_code);
                let next_method_str = next_method.as_str().to_string();
                let switched_to_bodyless =
                    matches!(next_method_str.as_str(), "GET" | "HEAD")
                        && !matches!(method.as_str(), "GET" | "HEAD");
                if !same_origin(&base, &target) {
                    for name in ["authorization", "cookie", "proxy-authorization", "host"] {
                        headers.remove(name);
                    }
                }
                if switched_to_bodyless || (next_method_str == "GET" && status_code == 303) {
                    body = None;
                    stream_body = None;
                    for name in ["content-length", "content-type", "content-encoding"] {
                        headers.remove(name);
                    }
                }
                method = next_method_str;
                apply_hop_cookies(&mut headers, &hop_cookies, &target_url);
                current_url = target;
                drop(stream);
                continue;
            }
        }

        let mut wire_bytes = Vec::new();
        let mut body_truncated = false;
        loop {
            match stream.recv_data().await {
                Ok(Some(mut chunk)) => {
                    let remaining = chunk.remaining();
                    if wire_bytes.len().saturating_add(remaining) > max_body_bytes {
                        let need = max_body_bytes.saturating_sub(wire_bytes.len());
                        if need > 0 {
                            let take = chunk.copy_to_bytes(need);
                            wire_bytes.extend_from_slice(&take);
                        }
                        body_truncated = true;
                        break;
                    }
                    let take = chunk.copy_to_bytes(remaining);
                    wire_bytes.extend_from_slice(&take);
                }
                Ok(None) => break,
                Err(err) => {
                    return Err(HttpError::Body(format!("HTTP/3 读取响应体失败：{err}")));
                }
            }
        }
        drop(stream);
        if let Some((_, endpoint, drive, _)) = h3_conn.take() {
            drive.abort();
            endpoint.close(quinn::VarInt::from_u32(0), b"");
        }

        let content_type = response_headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        let charset_label = parse_charset(&content_type);
        let wire_bytes_len = wire_bytes.len();
        let encodings: Vec<String> = response_headers
            .iter()
            .filter(|(name, _)| name.eq_ignore_ascii_case("content-encoding"))
            .flat_map(|(_, value)| value.split(','))
            .map(|token| token.trim().to_ascii_lowercase())
            .filter(|token| !token.is_empty() && token != "identity")
            .collect();
        let mut encoding_note: Option<String> = None;
        let bytes = if encodings.is_empty() {
            wire_bytes
        } else {
            let original = wire_bytes;
            let mut current = original.clone();
            if body_truncated {
                encoding_note = Some("传输内容超过上限，未解压并保留原始字节".to_string());
                original
            } else {
                let mut failed = false;
                for encoding in encodings.iter().rev() {
                    match decompress_bytes(encoding, &current, max_body_bytes) {
                        Ok((decoded, truncated)) => {
                            current = decoded;
                            if truncated {
                                body_truncated = true;
                            }
                        }
                        Err(err) => {
                            encoding_note = Some(format!(
                                "{} 解压失败：{}；已回退原始字节",
                                encoding.to_ascii_uppercase(),
                                err
                            ));
                            failed = true;
                            break;
                        }
                    }
                }
                if failed {
                    original
                } else {
                    current
                }
            }
        };
        let hop_total = hop_start.elapsed();
        let elapsed_ms = started.elapsed().as_millis();
        let ttfb_ms = ttfb.as_millis() as u64;
        let download_ms = hop_total.saturating_sub(ttfb).as_millis() as u64;
        let is_binary = looks_binary(&bytes, &content_type);
        let (body_text, charset, decode_error) = decode_body(&bytes, charset_label.as_deref());
        let headers_bytes_len = header_size("HTTP/3", status_code, &status_text, &response_headers);
        let mut bytes = bytes;
        bytes.shrink_to_fit();
        return Ok(HttpResponseData {
            status: status_code,
            status_text,
            http_version: "HTTP/3".into(),
            elapsed_ms,
            body_bytes_len: bytes.len(),
            wire_bytes_len,
            encodings,
            encoding_note,
            decode_error,
            headers_bytes_len,
            ttfb_ms,
            download_ms,
            timeline: None,
            redirects,
            redirect_security_note,
            set_cookies,
            headers: response_headers,
            body_text,
            body_bytes: bytes,
            body_truncated,
            is_binary,
            charset,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apilogue_core::Method;

    fn base_request(url: &str) -> PreparedRequest {
        PreparedRequest {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            stream_body: None,
            collect_timeline: false,
            timeout: Duration::from_secs(5),
            follow_redirects: true,
            max_redirects: 5,
            verify_tls: true,
            proxy: None,
            proxy_bypass: None,
            http_version: "http3".into(),
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            digest_auth: None,
            ntlm_auth: None,
        }
    }

    #[test]
    fn http3_rejects_plain_http() {
        let err = send_http3(&base_request("http://example.com/"), 1024, None).unwrap_err();
        assert!(format!("{err}").contains("仅支持 https://"));
    }

    #[test]
    fn http3_streams_file_and_multipart_body_with_upload_control() {
        // Cancelled uploads fail fast before any network access.
        let mut cancelled = base_request("https://127.0.0.1:1/upload");
        cancelled.stream_body = Some(StreamBody {
            parts: vec![apilogue_core::StreamPart::Bytes(b"x".to_vec())],
            total_len: 1,
        });
        let control = UploadControl::new(1);
        control.cancel();
        assert!(matches!(
            send_with_upload_control(&cancelled, control),
            Err(HttpError::Cancelled)
        ));

        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(IpAddr::V4(
                std::net::Ipv4Addr::LOCALHOST,
            )));
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().clone();
        let key_der = PrivatePkcs8KeyDer::from(key.serialize_der());
        let mut server_tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der.clone()], PrivateKeyDer::Pkcs8(key_der))
            .unwrap();
        server_tls.alpn_protocols = vec![b"h3".to_vec()];
        let server_crypto = quinn::crypto::rustls::QuicServerConfig::try_from(server_tls).unwrap();
        let server_config = quinn::ServerConfig::with_crypto(Arc::new(server_crypto));

        let (addr_tx, addr_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let endpoint = quinn::Endpoint::server(
                    server_config,
                    SocketAddr::from(([127, 0, 0, 1], 0)),
                )
                .unwrap();
                addr_tx.send(endpoint.local_addr().unwrap()).unwrap();
                let incoming = endpoint.accept().await.unwrap();
                let connection = incoming.await.unwrap();
                let mut h3_conn = h3::server::Connection::new(h3_quinn::Connection::new(connection))
                    .await
                    .unwrap();
                if let Ok(Some(resolver)) = h3_conn.accept().await {
                    let (req, mut stream) = resolver.resolve_request().await.unwrap();
                    let mut body = Vec::new();
                    while let Ok(Some(mut chunk)) = stream.recv_data().await {
                        let remaining = chunk.remaining();
                        let bytes = chunk.copy_to_bytes(remaining);
                        body.extend_from_slice(&bytes);
                    }
                    let total = body.len();
                    let head_len = total.min(48);
                    let tail_start = total.saturating_sub(48);
                    let reply = format!(
                        "path={};len={};head={};tail={};x-test={}",
                        req.uri().path(),
                        total,
                        String::from_utf8_lossy(&body[..head_len]),
                        String::from_utf8_lossy(&body[tail_start..]),
                        req.headers()
                            .get("x-test")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or("")
                    );
                    let response = http::Response::builder()
                        .status(200)
                        .header("content-type", "text/plain; charset=utf-8")
                        .body(())
                        .unwrap();
                    stream.send_response(response).await.unwrap();
                    stream.send_data(Bytes::from(reply)).await.unwrap();
                    stream.finish().await.unwrap();
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            });
        });

        let addr = addr_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("h3 server addr");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "apilogue-http3-stream-{}-{}",
            std::process::id(),
            stamp
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let ca_path = temp_dir.join("ca.pem");
        std::fs::write(
            &ca_path,
            format!(
                "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
                base64::engine::general_purpose::STANDARD.encode(cert_der.as_ref())
            ),
        )
        .unwrap();
        let file_content = "streaming-file-part-".repeat(4000);
        let upload_path = temp_dir.join("upload.txt");
        std::fs::write(&upload_path, file_content.as_bytes()).unwrap();
        let first = b"part-one:".to_vec();
        let last = b":part-two".to_vec();
        let total = first.len() as u64 + file_content.len() as u64 + last.len() as u64;
        let mut req = base_request(&format!("https://127.0.0.1:{}/upload", addr.port()));
        req.method = Method::Post;
        req.headers = vec![("X-Test".into(), "stream".into())];
        req.ca_cert_path = Some(ca_path.to_string_lossy().to_string());
        req.stream_body = Some(StreamBody {
            parts: vec![
                apilogue_core::StreamPart::Bytes(first),
                apilogue_core::StreamPart::File {
                    path: upload_path.to_string_lossy().to_string(),
                    len: file_content.len() as u64,
                },
                apilogue_core::StreamPart::Bytes(last),
            ],
            total_len: total,
        });
        let control = UploadControl::new(total);
        let response = send_with_upload_control(&req, control.clone()).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.http_version, "HTTP/3");
        assert_eq!(control.uploaded(), total);
        assert_eq!(control.percent(), 100);
        assert!(response.body_text.starts_with(&format!(
            "path=/upload;len={total};head=part-one:streaming-file-part-"
        )), "{}", response.body_text);
        assert!(response.body_text.contains("tail="), "{}", response.body_text);
        assert!(response.body_text.ends_with(";x-test=stream"), "{}", response.body_text);
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn http3_client_roundtrips_with_local_h3_server_and_custom_ca() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(IpAddr::V4(
                std::net::Ipv4Addr::LOCALHOST,
            )));
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().clone();
        let key_der = PrivatePkcs8KeyDer::from(key.serialize_der());
        let mut server_tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der.clone()], PrivateKeyDer::Pkcs8(key_der))
            .unwrap();
        server_tls.alpn_protocols = vec![b"h3".to_vec()];
        let server_crypto = quinn::crypto::rustls::QuicServerConfig::try_from(server_tls).unwrap();
        let server_config = quinn::ServerConfig::with_crypto(Arc::new(server_crypto));

        let (addr_tx, addr_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let endpoint = quinn::Endpoint::server(
                    server_config,
                    SocketAddr::from(([127, 0, 0, 1], 0)),
                )
                .unwrap();
                addr_tx.send(endpoint.local_addr().unwrap()).unwrap();
                let incoming = endpoint.accept().await.unwrap();
                let connection = incoming.await.unwrap();
                let mut h3_conn = h3::server::Connection::new(h3_quinn::Connection::new(connection))
                    .await
                    .unwrap();
                if let Ok(Some(resolver)) = h3_conn.accept().await {
                    let (req, mut stream) = resolver.resolve_request().await.unwrap();
                    let mut req_body = Vec::new();
                    while let Ok(Some(mut chunk)) = stream.recv_data().await {
                        let remaining = chunk.remaining();
                        let bytes = chunk.copy_to_bytes(remaining);
                        req_body.extend_from_slice(&bytes);
                    }
                    let body = format!(
                        "path={};body={};x-test={}",
                        req.uri().path(),
                        String::from_utf8_lossy(&req_body),
                        req.headers()
                            .get("x-test")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or("")
                    );
                    let response = http::Response::builder()
                        .status(200)
                        .header("content-type", "text/plain; charset=utf-8")
                        .header("set-cookie", "sid=h3; Path=/")
                        .body(())
                        .unwrap();
                    stream.send_response(response).await.unwrap();
                    stream.send_data(Bytes::from(body)).await.unwrap();
                    stream.finish().await.unwrap();
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            });
        });

        let addr = addr_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("h3 server addr");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "apilogue-http3-{}-{}",
            std::process::id(),
            stamp
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let ca_path = temp_dir.join("ca.pem");
        std::fs::write(
            &ca_path,
            format!(
                "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
                base64::engine::general_purpose::STANDARD.encode(cert_der.as_ref())
            ),
        )
        .unwrap();

        let mut req = base_request(&format!("https://127.0.0.1:{}/echo", addr.port()));
        req.method = Method::Post;
        req.headers = vec![("X-Test".into(), "yes".into())];
        req.body = Some(b"hello-h3".to_vec());
        req.ca_cert_path = Some(ca_path.to_string_lossy().to_string());
        let response = send(&req).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.http_version, "HTTP/3");
        assert_eq!(response.body_text, "path=/echo;body=hello-h3;x-test=yes");
        assert!(response
            .headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("set-cookie")
                && value == "sid=h3; Path=/"));
        assert_eq!(response.set_cookies.len(), 1);
        assert_eq!(response.set_cookies[0].value, "sid=h3; Path=/");
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn http3_reuses_connection_across_same_origin_redirect() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut params = rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(IpAddr::V4(
                std::net::Ipv4Addr::LOCALHOST,
            )));
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        let cert_der = cert.der().clone();
        let key_der = PrivatePkcs8KeyDer::from(key.serialize_der());
        let mut server_tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der.clone()], PrivateKeyDer::Pkcs8(key_der))
            .unwrap();
        server_tls.alpn_protocols = vec![b"h3".to_vec()];
        let server_crypto = quinn::crypto::rustls::QuicServerConfig::try_from(server_tls).unwrap();
        let server_config = quinn::ServerConfig::with_crypto(Arc::new(server_crypto));

        let (addr_tx, addr_rx) = std::sync::mpsc::channel();
        let server = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let endpoint = quinn::Endpoint::server(
                    server_config,
                    SocketAddr::from(([127, 0, 0, 1], 0)),
                )
                .unwrap();
                addr_tx.send(endpoint.local_addr().unwrap()).unwrap();
                let incoming = endpoint.accept().await.unwrap();
                let connection = incoming.await.unwrap();
                let mut h3_conn = h3::server::Connection::new(h3_quinn::Connection::new(connection))
                    .await
                    .unwrap();
                for _ in 0..2 {
                    let Some(resolver) = h3_conn.accept().await.unwrap() else {
                        break;
                    };
                    let (req, mut stream) = resolver.resolve_request().await.unwrap();
                    let path = req.uri().path().to_string();
                    if path == "/start" {
                        let response = http::Response::builder()
                            .status(302)
                            .header("location", "/final")
                            .body(())
                            .unwrap();
                        stream.send_response(response).await.unwrap();
                        stream.finish().await.unwrap();
                    } else {
                        let response = http::Response::builder()
                            .status(200)
                            .header("content-type", "text/plain; charset=utf-8")
                            .body(())
                            .unwrap();
                        stream.send_response(response).await.unwrap();
                        stream.send_data(Bytes::from_static(b"reused-ok")).await.unwrap();
                        stream.finish().await.unwrap();
                    }
                    drop(stream);
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            });
        });

        let addr = addr_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("h3 server addr");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!(
            "apilogue-http3-redirect-{}-{}",
            std::process::id(),
            stamp
        ));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let ca_path = temp_dir.join("ca.pem");
        std::fs::write(
            &ca_path,
            format!(
                "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
                base64::engine::general_purpose::STANDARD.encode(cert_der.as_ref())
            ),
        )
        .unwrap();
        let mut req = base_request(&format!("https://127.0.0.1:{}/start", addr.port()));
        req.ca_cert_path = Some(ca_path.to_string_lossy().to_string());
        let response = send(&req).unwrap();
        assert_eq!(response.status, 200);
        assert_eq!(response.body_text, "reused-ok");
        assert_eq!(response.redirects.len(), 1);
        assert_eq!(response.redirects[0].status, 302);
        assert_eq!(response.redirects[0].target_url, format!("https://127.0.0.1:{}/final", addr.port()));
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
