//! gRPC-over-HTTP/2 client (PRO-06) with TLS / mTLS / custom CA, deadlines,
//! metadata (including `-bin`), all four streaming modes and server
//! reflection, plus status detail decoding (`grpc-status-details-bin`).

use crate::codec;
use crate::proto::{
    schema_from_file_descriptors, GrpcMethodInfo, GrpcSchema, MethodDescriptor,
};
use crate::GrpcError;
use base64::Engine as _;
use bytes::Bytes;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{GzEncoder, ZlibEncoder};
use flate2::Compression;
use http::{HeaderMap, HeaderName, HeaderValue, Request};
use serde_json::Value;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use tokio::time::Instant;

pub type Result<T> = std::result::Result<T, GrpcError>;

const REFLECTION_V1ALPHA: &str = "/grpc.reflection.v1alpha.ServerReflection/ServerReflectionInfo";
const REFLECTION_V1: &str = "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo";

#[derive(Clone, Debug)]
pub struct GrpcEndpoint {
    /// `host:port` or `http(s)://host:port`.
    pub target: String,
    /// Used when `target` has no explicit scheme.
    pub tls: bool,
    pub verify_tls: bool,
    pub ca_cert_path: Option<String>,
    pub client_cert_path: Option<String>,
    pub client_cert_password: Option<String>,
    pub connect_timeout_ms: u64,
    pub default_deadline_ms: u64,
    pub max_message_bytes: usize,
    /// Optional HTTP CONNECT / SOCKS5 proxy URL.
    pub proxy: Option<String>,
    /// Force direct connections (bypass proxy).
    pub direct: bool,
}

impl Default for GrpcEndpoint {
    fn default() -> Self {
        Self {
            target: String::new(),
            tls: true,
            verify_tls: true,
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            connect_timeout_ms: 10_000,
            default_deadline_ms: 30_000,
            max_message_bytes: 16 * 1024 * 1024,
            proxy: None,
            direct: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrpcStatus {
    pub code: u32,
    pub name: String,
    pub message: String,
    pub details: Option<Value>,
}

impl GrpcStatus {
    pub fn ok() -> Self {
        Self {
            code: 0,
            name: "OK".into(),
            message: String::new(),
            details: None,
        }
    }
    pub fn from_code(code: u32, message: impl Into<String>) -> Self {
        Self {
            code,
            name: status_code_name(code).to_string(),
            message: message.into(),
            details: None,
        }
    }
    pub fn is_ok(&self) -> bool {
        self.code == 0
    }
}

pub fn status_code_name(code: u32) -> &'static str {
    match code {
        0 => "OK",
        1 => "CANCELLED",
        2 => "UNKNOWN",
        3 => "INVALID_ARGUMENT",
        4 => "DEADLINE_EXCEEDED",
        5 => "NOT_FOUND",
        6 => "ALREADY_EXISTS",
        7 => "PERMISSION_DENIED",
        8 => "RESOURCE_EXHAUSTED",
        9 => "FAILED_PRECONDITION",
        10 => "ABORTED",
        11 => "OUT_OF_RANGE",
        12 => "UNIMPLEMENTED",
        13 => "INTERNAL",
        14 => "UNAVAILABLE",
        15 => "DATA_LOSS",
        16 => "UNAUTHENTICATED",
        _ => "UNKNOWN_STATUS",
    }
}

#[derive(Clone, Debug)]
pub enum GrpcCommand {
    /// Send one protobuf message (client-streaming / bidi).
    Send { bytes: Vec<u8> },
    /// Half-close the request stream so the server can finish.
    HalfClose,
    /// Cancel the call and reset the stream.
    Cancel,
}

#[derive(Clone, Debug)]
pub enum GrpcEvent {
    /// Response headers received (also emitted for trailing-only responses).
    Headers {
        http_status: u16,
        content_type: String,
        metadata: Vec<(String, String)>,
    },
    /// One response message payload (protobuf bytes).
    Message { bytes: Vec<u8> },
    /// Final gRPC status (trailers / trailers-only / timeout / cancel).
    Status { status: GrpcStatus },
    /// Transport / protocol / config error.
    Error { message: String },
}

/// Request message compression for gRPC (`grpc-encoding`). Responses are
/// always decompressed for `gzip` / `deflate` / `zstd` / `snappy` when the
/// server sends `grpc-encoding`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GrpcCompression {
    #[default]
    None,
    Gzip,
    Deflate,
    Zstd,
    Snappy,
}

impl GrpcCompression {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Gzip,
        Self::Deflate,
        Self::Zstd,
        Self::Snappy,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::None => "identity",
            Self::Gzip => "gzip",
            Self::Deflate => "deflate",
            Self::Zstd => "zstd",
            Self::Snappy => "snappy",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "不压缩",
            Self::Gzip => "gzip",
            Self::Deflate => "deflate",
            Self::Zstd => "zstd",
            Self::Snappy => "snappy",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id.trim().to_ascii_lowercase().as_str() {
            "gzip" | "x-gzip" => Self::Gzip,
            "deflate" | "zlib" => Self::Deflate,
            "zstd" => Self::Zstd,
            "snappy" | "x-snappy" => Self::Snappy,
            _ => Self::None,
        }
    }

    pub fn is_enabled(self) -> bool {
        !matches!(self, Self::None)
    }
}

#[derive(Clone, Debug)]
pub struct GrpcCallConfig {
    pub method_path: String,
    pub request_streaming: bool,
    pub response_streaming: bool,
    pub metadata: Vec<(String, String)>,
    /// For unary / server-streaming calls the request frame is sent
    /// immediately with END_STREAM. For client / bidi streaming this optional
    /// initial message is sent first and the stream stays open.
    pub initial_message: Option<Vec<u8>>,
    pub deadline_ms: u64,
    /// Used to decode `grpc-status-details-bin` `Any` details.
    pub schema: Option<Arc<GrpcSchema>>,
    /// Outgoing message compression (`identity` / `gzip` / `deflate` / `zstd` / `snappy`).
    pub compression: GrpcCompression,
}

fn err(msg: impl Into<String>) -> GrpcError {
    GrpcError::new(msg)
}

#[derive(Clone, Debug)]
struct NormalizedEndpoint {
    tls: bool,
    scheme: &'static str,
    host: String,
    port: u16,
    authority: String,
}

fn normalize_endpoint(endpoint: &GrpcEndpoint) -> Result<NormalizedEndpoint> {
    let raw = endpoint.target.trim();
    if raw.is_empty() {
        return Err(err("请填写 gRPC 服务器地址（例如 127.0.0.1:50051）"));
    }
    let explicit_tls = if raw.starts_with("https://") || raw.starts_with("grpcs://") {
        Some(true)
    } else if raw.starts_with("http://") || raw.starts_with("grpc://") {
        Some(false)
    } else {
        None
    };
    let url = if raw.contains("://") {
        let normalized = raw
            .replacen("grpcs://", "https://", 1)
            .replacen("grpc://", "http://", 1);
        url::Url::parse(&normalized)
            .map_err(|e| err(format!("gRPC 服务器地址无效：{e}")))?
    } else {
        url::Url::parse(&format!(
            "{}://{}",
            if endpoint.tls { "https" } else { "http" },
            raw
        ))
        .map_err(|e| err(format!("gRPC 服务器地址无效：{e}")))?
    };
    let host = url
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| err("gRPC 服务器地址缺少主机名"))?
        .to_string();
    let tls = explicit_tls.unwrap_or(endpoint.tls);
    let port = url.port().unwrap_or(if tls { 443 } else { 80 });
    let host_clean = host.trim_start_matches('[').trim_end_matches(']').to_string();
    let default_port = if tls { 443 } else { 80 };
    let authority = if port == default_port {
        host.clone()
    } else {
        format!("{host}:{port}")
    };
    Ok(NormalizedEndpoint {
        tls,
        scheme: if tls { "https" } else { "http" },
        host: host_clean,
        port,
        authority,
    })
}

fn pem_certificate_blocks(pem: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = pem;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let tail = &rest[start..];
        let Some(end) = tail.find("-----END CERTIFICATE-----") else {
            break;
        };
        out.push(tail[..end + "-----END CERTIFICATE-----".len()].to_string());
        rest = &tail[end + "-----END CERTIFICATE-----".len()..];
    }
    out
}

fn build_tls_connector(endpoint: &GrpcEndpoint) -> Result<native_tls::TlsConnector> {
    let mut builder = native_tls::TlsConnector::builder();
    if !endpoint.verify_tls {
        builder.danger_accept_invalid_certs(true);
        builder.danger_accept_invalid_hostnames(true);
    }
    if let Some(path) = endpoint
        .ca_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let pem = std::fs::read_to_string(path)
            .map_err(|e| err(format!("无法读取自定义 CA 证书 `{path}`：{e}")))?;
        let blocks = pem_certificate_blocks(&pem);
        if blocks.is_empty() {
            return Err(err(format!(
                "自定义 CA 证书 `{path}` 不包含有效 CERTIFICATE 块"
            )));
        }
        for block in blocks {
            let cert = native_tls::Certificate::from_pem(block.as_bytes())
                .map_err(|e| err(format!("自定义 CA 证书解析失败：{e}")))?;
            builder.add_root_certificate(cert);
        }
    }
    if let Some(path) = endpoint
        .client_cert_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let bytes = std::fs::read(path)
            .map_err(|e| err(format!("无法读取客户端证书 `{path}`：{e}")))?;
        let password = endpoint.client_cert_password.as_deref().unwrap_or("");
        let identity = native_tls::Identity::from_pkcs12(&bytes, password)
            .map_err(|e| err(format!("客户端证书（PKCS#12）解析失败：{e}")))?;
        builder.identity(identity);
    }
    builder.request_alpns(&["h2"]);
    builder
        .build()
        .map_err(|e| err(format!("TLS 初始化失败：{e}")))
}

async fn connect_tcp(
    endpoint: &GrpcEndpoint,
    target: &NormalizedEndpoint,
    connect_timeout: Duration,
) -> Result<tokio::net::TcpStream> {
    let proxy = if endpoint.direct {
        None
    } else {
        endpoint
            .proxy
            .as_deref()
            .map(str::trim)
            .filter(|proxy| !proxy.is_empty())
    };
    if let Some(proxy_raw) = proxy {
        let proxy = proxy_raw.to_string();
        let host = target.host.clone();
        let port = target.port;
        let timeout = connect_timeout;
        let std_stream = tokio::time::timeout(
            connect_timeout,
            tokio::task::spawn_blocking(move || {
                apilogue_websocket::open_proxy_tunnel(&proxy, &host, port, timeout).map_err(
                    |e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()),
                )
            }),
        )
        .await
        .map_err(|_| err(format!("代理连接 {} 超时", target.authority)))?
        .map_err(|e| err(format!("代理连接任务失败（{}）：{e}", target.authority)))?
        .map_err(|e| err(format!("代理连接失败（{}）：{e}", target.authority)))?;
        let _ = std_stream.set_read_timeout(None);
        let _ = std_stream.set_write_timeout(None);
        std_stream
            .set_nonblocking(true)
            .map_err(|e| err(format!("代理连接设置非阻塞失败：{e}")))?;
        return tokio::net::TcpStream::from_std(std_stream)
            .map_err(|e| err(format!("代理连接注册到运行时失败：{e}")));
    }
    tokio::time::timeout(
        connect_timeout,
        tokio::net::TcpStream::connect((target.host.as_str(), target.port)),
    )
    .await
    .map_err(|_| err(format!("连接 {} 超时", target.authority)))?
    .map_err(|e| err(format!("连接 {} 失败：{e}", target.authority)))
}

async fn open_h2(
    endpoint: &GrpcEndpoint,
) -> Result<(h2::client::SendRequest<Bytes>, NormalizedEndpoint)> {
    let target = normalize_endpoint(endpoint)?;
    let connect_timeout = Duration::from_millis(endpoint.connect_timeout_ms.max(100));
    let tcp = connect_tcp(endpoint, &target, connect_timeout).await?;
    let _ = tcp.set_nodelay(true);
    if target.tls {
        let connector = build_tls_connector(endpoint)?;
        let connector = tokio_native_tls::TlsConnector::from(connector);
        let tls = tokio::time::timeout(
            connect_timeout,
            connector.connect(&target.host, tcp),
        )
        .await
        .map_err(|_| err(format!("TLS 握手超时（{}）", target.authority)))?
        .map_err(|e| err(format!("TLS 握手失败（{}）：{e}", target.authority)))?;
        let (send, conn) = h2::client::handshake(tls)
            .await
            .map_err(|e| err(format!("HTTP/2 协商失败：{e}")))?;
        tokio::spawn(async move {
            let _ = conn.await;
        });
        Ok((send, target))
    } else {
        let (send, conn) = h2::client::handshake(tcp)
            .await
            .map_err(|e| err(format!("HTTP/2 握手失败：{e}")))?;
        tokio::spawn(async move {
            let _ = conn.await;
        });
        Ok((send, target))
    }
}

/// `-bin` metadata values are transported as base64; accept either base64 or
/// raw text (raw text is UTF-8 encoded then base64 encoded).
fn normalize_metadata_value(key: &str, value: &str) -> Result<HeaderValue> {
    let lower = key.to_ascii_lowercase();
    if lower.ends_with("-bin") {
        let trimmed = value.trim();
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(trimmed)
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(trimmed));
        let encoded = if decoded.is_ok() {
            trimmed.to_string()
        } else {
            base64::engine::general_purpose::STANDARD.encode(value.as_bytes())
        };
        HeaderValue::from_str(&encoded)
            .map_err(|_| err(format!("Metadata `{key}` 的值不是有效 ASCII")))
    } else {
        HeaderValue::from_str(value).map_err(|_| err(format!("Metadata `{key}` 含无效字符")))
    }
}

fn build_request(
    target: &NormalizedEndpoint,
    method_path: &str,
    metadata: &[(String, String)],
    deadline_ms: u64,
    compression: GrpcCompression,
) -> Result<http::Request<()>> {
    let path = if method_path.starts_with('/') {
        method_path.to_string()
    } else {
        format!("/{method_path}")
    };
    if path.matches('/').count() < 2 {
        return Err(err(format!(
            "gRPC 方法路径无效：`{method_path}`（应为 /package.Service/Method）"
        )));
    }
    let uri: http::Uri = format!("{}://{}{}", target.scheme, target.authority, path)
        .parse()
        .map_err(|e| err(format!("gRPC 请求 URI 无效：{e}")))?;
    let timeout = deadline_ms.max(1).min(3_600_000);
    let mut builder = Request::builder()
        .method("POST")
        .uri(uri)
        .version(http::Version::HTTP_2)
        .header("te", "trailers")
        .header("grpc-accept-encoding", "gzip, deflate, zstd, snappy")
        .header("user-agent", format!("Apilogue/{}", env!("CARGO_PKG_VERSION")))
        .header("grpc-timeout", format!("{timeout}m"));
    if compression.is_enabled() {
        builder = builder.header("grpc-encoding", compression.id());
    }
    let mut content_type = "application/grpc+proto".to_string();
    for (key, value) in metadata {
        let lower = key.trim().to_ascii_lowercase();
        if lower == "content-type" {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                content_type = trimmed.to_string();
            }
            continue;
        }
        if lower.is_empty()
            || lower.starts_with(':')
            || lower == "te"
            || lower == "grpc-timeout"
            || lower == "grpc-encoding"
            || lower == "grpc-accept-encoding"
        {
            continue;
        }
        let name = HeaderName::from_bytes(lower.as_bytes())
            .map_err(|_| err(format!("Metadata 名称无效：`{key}`")))?;
        builder = builder.header(name, normalize_metadata_value(&lower, value)?);
    }
    builder = builder.header("content-type", content_type);
    builder
        .body(())
        .map_err(|e| err(format!("构造 gRPC 请求失败：{e}")))
}

fn compress_grpc_payload(compression: GrpcCompression, bytes: &[u8]) -> Result<Vec<u8>> {
    match compression {
        GrpcCompression::None => Ok(bytes.to_vec()),
        GrpcCompression::Gzip => {
            let mut encoder =
                GzEncoder::new(Vec::new(), Compression::new(6));
            encoder
                .write_all(bytes)
                .map_err(|e| err(format!("gzip 压缩失败：{e}")))?;
            encoder
                .finish()
                .map_err(|e| err(format!("gzip 压缩失败：{e}")))
        }
        GrpcCompression::Deflate => {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::new(6));
            encoder
                .write_all(bytes)
                .map_err(|e| err(format!("deflate 压缩失败：{e}")))?;
            encoder
                .finish()
                .map_err(|e| err(format!("deflate 压缩失败：{e}")))
        }
        GrpcCompression::Zstd => zstd::stream::encode_all(bytes, 3)
            .map_err(|e| err(format!("zstd 压缩失败：{e}"))),
        GrpcCompression::Snappy => snap::raw::Encoder::new()
            .compress_vec(bytes)
            .map_err(|e| err(format!("snappy 压缩失败：{e}"))),
    }
}

fn decompress_grpc_payload(encoding: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    let lower = encoding.trim().to_ascii_lowercase();
    match lower.as_str() {
        "" | "identity" => Ok(bytes.to_vec()),
        "gzip" | "x-gzip" => {
            let mut decoder = GzDecoder::new(bytes);
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|e| err(format!("解压 gzip gRPC 消息失败：{e}")))?;
            Ok(out)
        }
        "deflate" | "zlib" => {
            let mut out = Vec::new();
            let mut zlib = ZlibDecoder::new(bytes);
            if zlib.read_to_end(&mut out).is_ok() {
                return Ok(out);
            }
            out.clear();
            let mut raw = DeflateDecoder::new(bytes);
            raw.read_to_end(&mut out)
                .map_err(|e| err(format!("解压 deflate gRPC 消息失败：{e}")))?;
            Ok(out)
        }
        "zstd" => {
            let mut decoder = zstd::stream::read::Decoder::new(bytes)
                .map_err(|e| err(format!("初始化解压 zstd gRPC 消息失败：{e}")))?;
            let mut out = Vec::new();
            decoder
                .read_to_end(&mut out)
                .map_err(|e| err(format!("解压 zstd gRPC 消息失败：{e}")))?;
            Ok(out)
        }
        "snappy" | "x-snappy" => snap::raw::Decoder::new()
            .decompress_vec(bytes)
            .map_err(|e| err(format!("解压 snappy gRPC 消息失败：{e}"))),
        other => Err(err(format!(
            "不支持的 gRPC 压缩编码 `{other}`（支持 gzip / deflate / zstd / snappy）"
        ))),
    }
}

fn frame_message(bytes: &[u8], compression: GrpcCompression) -> Result<Bytes> {
    if bytes.is_empty() {
        return Ok(Bytes::from_static(&[0, 0, 0, 0, 0]));
    }
    let payload = compress_grpc_payload(compression, bytes)?;
    let mut out = Vec::with_capacity(payload.len() + 5);
    out.push(if compression.is_enabled() { 1 } else { 0 });
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(&payload);
    Ok(Bytes::from(out))
}

async fn send_frame(
    stream: &mut h2::SendStream<Bytes>,
    frame: Bytes,
    end_stream: bool,
) -> Result<()> {
    if frame.is_empty() {
        stream
            .send_data(frame, end_stream)
            .map_err(|e| err(format!("发送请求失败：{e}")))?;
        return Ok(());
    }
    let need = frame.len();
    stream.reserve_capacity(need);
    let capacity = std::future::poll_fn(|cx| stream.poll_capacity(cx))
        .await
        .ok_or_else(|| err("请求流已关闭"))?
        .map_err(|e| err(format!("请求流错误：{e}")))?;
    if capacity < need {
        // h2 gives at least some capacity; reserve again and wait for more.
        loop {
            stream.reserve_capacity(need);
            let cap = std::future::poll_fn(|cx| stream.poll_capacity(cx))
                .await
                .ok_or_else(|| err("请求流已关闭"))?
                .map_err(|e| err(format!("请求流错误：{e}")))?;
            if cap >= need {
                break;
            }
        }
    }
    stream
        .send_data(frame, end_stream)
        .map_err(|e| err(format!("发送请求消息失败：{e}")))
}

fn parse_headers(headers: &HeaderMap) -> (u32, String, Option<Vec<u8>>) {
    let code = headers
        .get("grpc-status")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u32>().ok());
    let message = headers
        .get("grpc-message")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode_message)
        .unwrap_or_default();
    let details = headers
        .get("grpc-status-details-bin")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            base64::engine::general_purpose::STANDARD
                .decode(s.trim())
                .ok()
        });
    (code.unwrap_or(0), message, details)
}

fn percent_decode_message(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn header_list(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                String::from_utf8_lossy(value.as_bytes()).to_string(),
            )
        })
        .collect()
}

fn build_status(
    code: u32,
    message: String,
    details: Option<Vec<u8>>,
    schema: Option<&GrpcSchema>,
) -> GrpcStatus {
    let mut status = GrpcStatus::from_code(code, message);
    if let Some(raw) = details {
        let fallback = crate::proto::builtin_schema();
        let schema = schema.unwrap_or(&fallback);
        match codec::decode_message(schema, "google.rpc.Status", &raw) {
            Ok(mut value) => {
                if let Value::Object(map) = &mut value {
                    map.remove("code");
                    map.remove("message");
                }
                status.details = Some(value);
                if let Some(Value::Object(map)) = status.details.as_ref() {
                    if let Some(msg) = map.get("message").and_then(|v| v.as_str()) {
                        if status.message.is_empty() && !msg.is_empty() {
                            status.message = msg.to_string();
                        }
                    }
                }
            }
            Err(e) => {
                status.details = Some(serde_json::json!({
                    "raw_base64": base64::engine::general_purpose::STANDARD.encode(&raw),
                    "decode_error": e.to_string(),
                }));
            }
        }
    }
    status
}

/// Start a gRPC call on a background thread. Events are delivered through the
/// returned receiver; client / bidi calls use the command sender to send
/// messages and half-close the request stream.
pub fn start_call(
    endpoint: GrpcEndpoint,
    config: GrpcCallConfig,
) -> Result<(Sender<GrpcCommand>, Receiver<GrpcEvent>)> {
    let _ = normalize_endpoint(&endpoint)?;
    let (cmd_tx, cmd_rx) = mpsc::channel::<GrpcCommand>();
    let (evt_tx, evt_rx) = mpsc::channel::<GrpcEvent>();
    std::thread::Builder::new()
        .name("apilogue-grpc-call".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = evt_tx.send(GrpcEvent::Error {
                        message: format!("无法启动 gRPC 运行时：{e}"),
                    });
                    return;
                }
            };
            rt.block_on(run_call(endpoint, config, cmd_rx, evt_tx));
        })
        .map_err(|e| err(format!("无法启动 gRPC 调用线程：{e}")))?;
    Ok((cmd_tx, evt_rx))
}

async fn run_call(
    endpoint: GrpcEndpoint,
    config: GrpcCallConfig,
    cmd_rx: Receiver<GrpcCommand>,
    evt_tx: Sender<GrpcEvent>,
) {
    if let Err(e) = run_call_inner(endpoint, config, cmd_rx, evt_tx.clone()).await {
        let _ = evt_tx.send(GrpcEvent::Error {
            message: e.to_string(),
        });
    }
}

async fn run_call_inner(
    endpoint: GrpcEndpoint,
    config: GrpcCallConfig,
    cmd_rx: Receiver<GrpcCommand>,
    evt_tx: Sender<GrpcEvent>,
) -> Result<()> {
    let (mut send_req, target) = open_h2(&endpoint).await?;
    let deadline_ms = if config.deadline_ms == 0 {
        endpoint.default_deadline_ms.max(100)
    } else {
        config.deadline_ms
    };
    let compression = config.compression;
    let request = build_request(
        &target,
        &config.method_path,
        &config.metadata,
        deadline_ms,
        compression,
    )?;
    let (mut resp_fut, send_stream) = send_req
        .send_request(request, false)
        .map_err(|e| err(format!("发起 gRPC 请求失败：{e}")))?;
    let deadline_sleep =
        tokio::time::sleep_until(Instant::now() + Duration::from_millis(deadline_ms));
    tokio::pin!(deadline_sleep);
    let schema = config.schema.clone();
    let max_message_bytes = endpoint.max_message_bytes.clamp(1024, 128 * 1024 * 1024);

    let mut send_stream = Some(send_stream);
    if let Some(initial) = &config.initial_message {
        if let Some(stream) = send_stream.as_mut() {
            let end_stream = !config.request_streaming;
            send_frame(stream, frame_message(initial, compression)?, end_stream).await?;
            if end_stream {
                send_stream = None;
            }
        }
    } else if !config.request_streaming {
        if let Some(stream) = send_stream.as_mut() {
            send_frame(stream, frame_message(&[], compression)?, true).await?;
            send_stream = None;
        }
    }

    let (bridge_tx, mut bridge_rx) = tokio::sync::mpsc::unbounded_channel::<GrpcCommand>();
    std::thread::spawn(move || {
        while let Ok(cmd) = cmd_rx.recv() {
            if bridge_tx.send(cmd).is_err() {
                break;
            }
        }
    });
    let (done_tx, mut done_rx) = tokio::sync::oneshot::channel::<()>();
    let mut done_tx = Some(done_tx);
    let mut got_response = false;
    let mut reader_started = false;
    let mut reader_handle: Option<tokio::task::JoinHandle<()>> = None;
    let mut cmd_open = true;
    let mut finished = false;

    while !finished {
        tokio::select! {
            _ = &mut deadline_sleep => {
                let status = GrpcStatus::from_code(
                    4,
                    format!("deadline exceeded（{deadline_ms} ms）"),
                );
                let _ = evt_tx.send(GrpcEvent::Status { status });
                finished = true;
            }
            response = &mut resp_fut, if !got_response => {
                got_response = true;
                match response {
                    Ok(response) => {
                        let (parts, body) = response.into_parts();
                        let http_status = parts.status.as_u16();
                        let content_type = parts
                            .headers
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_string();
                        let initial_headers = parts.headers.clone();
                        let _ = evt_tx.send(GrpcEvent::Headers {
                            http_status,
                            content_type: content_type.clone(),
                            metadata: header_list(&parts.headers),
                        });
                        if http_status != 200 {
                            let _ = evt_tx.send(GrpcEvent::Error {
                                message: format!(
                                    "gRPC HTTP 状态 {}（期望 200；content-type={}）",
                                    http_status,
                                    if content_type.is_empty() { "缺失" } else { &content_type }
                                ),
                            });
                        }
                        if initial_headers.contains_key("grpc-status") {
                            let (code, message, details) = parse_headers(&initial_headers);
                            let status_code = if code == 0 && http_status != 200 {
                                2
                            } else {
                                code
                            };
                            let status = build_status(
                                status_code,
                                message,
                                details,
                                schema.as_deref(),
                            );
                            let _ = evt_tx.send(GrpcEvent::Status { status });
                            finished = true;
                        } else {
                            let tx = evt_tx.clone();
                            let schema = schema.clone();
                            let done = done_tx.take();
                            reader_handle = Some(tokio::spawn(async move {
                                read_response(
                                    body,
                                    initial_headers,
                                    http_status,
                                    tx,
                                    schema,
                                    max_message_bytes,
                                )
                                .await;
                                if let Some(done) = done {
                                    let _ = done.send(());
                                }
                            }));
                            reader_started = true;
                        }
                    }
                    Err(e) => {
                        let _ = evt_tx.send(GrpcEvent::Error {
                            message: format!("gRPC 响应失败：{e}"),
                        });
                        finished = true;
                    }
                }
            }
            cmd = bridge_rx.recv(), if cmd_open && !finished => {
                match cmd {
                    Some(GrpcCommand::Send { bytes }) => {
                        if let Some(stream) = send_stream.as_mut() {
                            let frame = match frame_message(&bytes, compression) {
                                Ok(frame) => frame,
                                Err(e) => {
                                    let _ = evt_tx.send(GrpcEvent::Error {
                                        message: e.to_string(),
                                    });
                                    finished = true;
                                    continue;
                                }
                            };
                            if let Err(e) = send_frame(stream, frame, false).await {
                                let _ = evt_tx.send(GrpcEvent::Error {
                                    message: e.to_string(),
                                });
                                finished = true;
                            }
                        } else {
                            let _ = evt_tx.send(GrpcEvent::Error {
                                message: "请求流已关闭，无法继续发送消息".into(),
                            });
                        }
                    }
                    Some(GrpcCommand::HalfClose) => {
                        if let Some(mut stream) = send_stream.take() {
                            let _ = stream.send_data(Bytes::new(), true);
                        }
                    }
                    Some(GrpcCommand::Cancel) => {
                        let status = GrpcStatus::from_code(1, "调用已取消");
                        let _ = evt_tx.send(GrpcEvent::Status { status });
                        finished = true;
                    }
                    None => {
                        cmd_open = false;
                        if let Some(mut stream) = send_stream.take() {
                            let _ = stream.send_data(Bytes::new(), true);
                        }
                    }
                }
            }
            _ = &mut done_rx, if reader_started => {
                finished = true;
            }
        }
    }
    if let Some(handle) = reader_handle {
        handle.abort();
    }
    drop(send_stream);
    Ok(())
}

async fn read_response(
    mut body: h2::RecvStream,
    initial_headers: HeaderMap,
    http_status: u16,
    evt_tx: Sender<GrpcEvent>,
    schema: Option<Arc<GrpcSchema>>,
    max_message_bytes: usize,
) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut protocol_error: Option<String> = None;
    let response_encoding = initial_headers
        .get("grpc-encoding")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("identity")
        .trim()
        .to_ascii_lowercase();
    loop {
        match body.data().await {
            Some(Ok(chunk)) => {
                buffer.extend_from_slice(&chunk);
                loop {
                    if buffer.len() < 5 {
                        break;
                    }
                    let compressed_flag = buffer[0];
                    let len =
                        u32::from_be_bytes([buffer[1], buffer[2], buffer[3], buffer[4]]) as usize;
                    if compressed_flag > 1 {
                        protocol_error =
                            Some(format!("gRPC 响应压缩标志无效：{compressed_flag}"));
                        break;
                    }
                    if compressed_flag == 1
                        && (response_encoding.is_empty() || response_encoding == "identity")
                    {
                        protocol_error = Some(
                            "gRPC 响应帧标记为压缩，但响应头未声明 grpc-encoding".into(),
                        );
                        break;
                    }
                    let wire_limit = max_message_bytes.saturating_add(1024 * 1024);
                    if len > wire_limit {
                        protocol_error = Some(format!(
                            "gRPC 响应消息过大（压缩后 {len} 字节，上限约 {max_message_bytes}）"
                        ));
                        break;
                    }
                    if buffer.len() < 5 + len {
                        break;
                    }
                    let raw = buffer[5..5 + len].to_vec();
                    buffer.drain(..5 + len);
                    let payload = if compressed_flag == 1 {
                        match decompress_grpc_payload(&response_encoding, &raw) {
                            Ok(payload) => payload,
                            Err(error) => {
                                protocol_error = Some(error.to_string());
                                break;
                            }
                        }
                    } else {
                        raw
                    };
                    if payload.len() > max_message_bytes {
                        protocol_error = Some(format!(
                            "gRPC 响应消息过大（解压后 {} 字节，上限 {max_message_bytes}）",
                            payload.len()
                        ));
                        break;
                    }
                    let _ = evt_tx.send(GrpcEvent::Message { bytes: payload });
                }
                if protocol_error.is_some() {
                    break;
                }
            }
            Some(Err(e)) => {
                protocol_error = Some(format!("读取 gRPC 响应失败：{e}"));
                break;
            }
            None => break,
        }
    }
    if let Some(message) = protocol_error {
        let _ = evt_tx.send(GrpcEvent::Error { message });
    }
    let trailers = match body.trailers().await {
        Ok(t) => t,
        Err(e) => {
            let _ = evt_tx.send(GrpcEvent::Error {
                message: format!("读取 gRPC trailers 失败：{e}"),
            });
            None
        }
    };
    let has_status = trailers
        .as_ref()
        .map(|t| t.contains_key("grpc-status"))
        .unwrap_or(false)
        || initial_headers.contains_key("grpc-status");
    let (mut code, message, details) = if let Some(ref trailers) = trailers {
        parse_headers(trailers)
    } else {
        parse_headers(&initial_headers)
    };
    if !has_status {
        code = 2;
    }
    let mut status = build_status(code, message, details, schema.as_deref());
    if !has_status {
        status.message = if http_status != 200 {
            format!("HTTP {http_status}，且未收到 grpc-status")
        } else {
            "连接关闭前未收到 grpc-status".into()
        };
    }
    let _ = evt_tx.send(GrpcEvent::Status { status });
}

/* ------------------------------- reflection ------------------------------ */

fn encode_reflection_request(field: u32, value: &str) -> Vec<u8> {
    let mut out = Vec::new();
    codec::write_varint(&mut out, ((field as u64) << 3) | 2);
    codec::write_varint(&mut out, value.len() as u64);
    out.extend_from_slice(value.as_bytes());
    out
}

struct ReflectionWire<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ReflectionWire<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    fn next(&mut self) -> Option<Result<(u32, u8, Vec<u8>)>> {
        if self.pos >= self.bytes.len() {
            return None;
        }
        let tag = match codec::read_varint(self.bytes, &mut self.pos) {
            Ok(v) => v,
            Err(e) => return Some(Err(e)),
        };
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        match wire {
            0 => match codec::read_varint(self.bytes, &mut self.pos) {
                Ok(v) => Some(Ok((number, wire, v.to_le_bytes().to_vec()))),
                Err(e) => Some(Err(e)),
            },
            1 => {
                if self.pos + 8 > self.bytes.len() {
                    return Some(Err(err("reflection 响应截断")));
                }
                let v = self.bytes[self.pos..self.pos + 8].to_vec();
                self.pos += 8;
                Some(Ok((number, wire, v)))
            }
            2 => {
                let len = match codec::read_varint(self.bytes, &mut self.pos) {
                    Ok(v) => v as usize,
                    Err(e) => return Some(Err(e)),
                };
                if self.pos + len > self.bytes.len() {
                    return Some(Err(err("reflection 响应截断")));
                }
                let v = self.bytes[self.pos..self.pos + len].to_vec();
                self.pos += len;
                Some(Ok((number, wire, v)))
            }
            5 => {
                if self.pos + 4 > self.bytes.len() {
                    return Some(Err(err("reflection 响应截断")));
                }
                let v = self.bytes[self.pos..self.pos + 4].to_vec();
                self.pos += 4;
                Some(Ok((number, wire, v)))
            }
            _ => Some(Err(err("reflection 响应 wire 类型无效"))),
        }
    }
}

fn u64_from_reflection(bytes: &[u8]) -> u64 {
    let mut arr = [0u8; 8];
    let len = bytes.len().min(8);
    arr[..len].copy_from_slice(&bytes[..len]);
    u64::from_le_bytes(arr)
}

struct ReflectionResponse {
    files: Vec<Vec<u8>>,
    services: Vec<String>,
    error: Option<(u32, String)>,
}

fn parse_reflection_response(bytes: &[u8]) -> Result<ReflectionResponse> {
    let mut out = ReflectionResponse {
        files: Vec::new(),
        services: Vec::new(),
        error: None,
    };
    let mut wire = ReflectionWire::new(bytes);
    while let Some(item) = wire.next() {
        let (number, _wire, payload) = item?;
        match number {
            4 => {
                let mut inner = ReflectionWire::new(&payload);
                while let Some(item) = inner.next() {
                    let (n, _, p) = item?;
                    if n == 1 {
                        out.files.push(p);
                    }
                }
            }
            6 => {
                let mut list = ReflectionWire::new(&payload);
                while let Some(item) = list.next() {
                    let (n, _, service_bytes) = item?;
                    if n != 1 {
                        continue;
                    }
                    let mut svc = ReflectionWire::new(&service_bytes);
                    while let Some(item) = svc.next() {
                        let (sn, _, name_bytes) = item?;
                        if sn == 1 {
                            out.services
                                .push(String::from_utf8_lossy(&name_bytes).to_string());
                        }
                    }
                }
            }
            7 => {
                let mut err_wire = ReflectionWire::new(&payload);
                let mut code = 0u32;
                let mut message = String::new();
                while let Some(item) = err_wire.next() {
                    let (n, _, p) = item?;
                    if n == 1 {
                        code = u64_from_reflection(&p) as u32;
                    } else if n == 2 {
                        message = String::from_utf8_lossy(&p).to_string();
                    }
                }
                out.error = Some((code, message));
            }
            _ => {}
        }
    }
    Ok(out)
}

async fn reflection_call_async(
    endpoint: &GrpcEndpoint,
    path: &str,
    request_bytes: &[u8],
) -> Result<ReflectionResponse> {
    let (mut send_req, target) = open_h2(endpoint).await?;
    let deadline_ms = endpoint.default_deadline_ms.max(1000);
    let request = build_request(&target, path, &[], deadline_ms, GrpcCompression::None)?;
    let (resp_fut, mut send_stream) = send_req
        .send_request(request, false)
        .map_err(|e| err(format!("发起反射请求失败：{e}")))?;
    send_frame(
        &mut send_stream,
        frame_message(request_bytes, GrpcCompression::None)?,
        true,
    )
    .await?;
    let response = tokio::time::timeout(Duration::from_millis(deadline_ms), resp_fut)
        .await
        .map_err(|_| err("gRPC 服务反射超时"))?
        .map_err(|e| err(format!("gRPC 服务反射失败：{e}")))?;
    let (parts, mut body) = response.into_parts();
    if parts.status.as_u16() != 200 {
        return Err(err(format!(
            "服务反射 HTTP 状态 {}",
            parts.status.as_u16()
        )));
    }
    let mut buffer = Vec::new();
    while let Some(chunk) = body.data().await {
        buffer.extend_from_slice(&chunk.map_err(|e| err(format!("读取反射响应失败：{e}")))?);
    }
    let trailers = body
        .trailers()
        .await
        .map_err(|e| err(format!("读取反射 trailers 失败：{e}")))?
        .unwrap_or_default();
    let mut status_headers = parts.headers.clone();
    for (k, v) in trailers.iter() {
        status_headers.insert(k.clone(), v.clone());
    }
    let (code, message, _) = parse_headers(&status_headers);
    if !status_headers.contains_key("grpc-status") {
        // Some servers send grpc-status in trailers only; if missing assume OK
        // when HTTP status was 200 and we got frames.
    } else if code != 0 {
        return Err(err(format!(
            "服务反射失败：{}（{}）{message}",
            status_code_name(code),
            code
        )));
    }
    // Parse gRPC frames from buffer.
    let reflection_encoding = parts
        .headers
        .get("grpc-encoding")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("identity")
        .trim()
        .to_ascii_lowercase();
    let mut pos = 0usize;
    let mut last = ReflectionResponse {
        files: Vec::new(),
        services: Vec::new(),
        error: None,
    };
    let mut got = false;
    while pos + 5 <= buffer.len() {
        let compressed = buffer[pos];
        let len = u32::from_be_bytes([
            buffer[pos + 1],
            buffer[pos + 2],
            buffer[pos + 3],
            buffer[pos + 4],
        ]) as usize;
        pos += 5;
        if compressed > 1 {
            return Err(err(format!("服务反射响应压缩标志无效：{compressed}")));
        }
        if pos + len > buffer.len() {
            break;
        }
        let raw = &buffer[pos..pos + len];
        pos += len;
        let decoded;
        let payload: &[u8] = if compressed == 1 {
            if reflection_encoding.is_empty() || reflection_encoding == "identity" {
                return Err(err("服务反射响应帧标记为压缩，但响应头未声明 grpc-encoding"));
            }
            decoded = decompress_grpc_payload(&reflection_encoding, raw)?;
            &decoded
        } else {
            raw
        };
        let parsed = parse_reflection_response(payload)?;
        if let Some((code, message)) = parsed.error {
            return Err(err(format!(
                "服务反射错误：{}（{code}）{message}",
                status_code_name(code)
            )));
        }
        if !parsed.files.is_empty() {
            last.files.extend(parsed.files);
        }
        if !parsed.services.is_empty() {
            last.services.extend(parsed.services);
        }
        got = true;
    }
    if !got {
        return Err(err("服务反射返回空响应"));
    }
    Ok(last)
}

fn blocking_runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| err(format!("无法启动 gRPC 运行时：{e}")))
}

fn reflection_call(endpoint: &GrpcEndpoint, request_bytes: &[u8]) -> Result<ReflectionResponse> {
    let rt = blocking_runtime()?;
    match rt.block_on(reflection_call_async(endpoint, REFLECTION_V1ALPHA, request_bytes)) {
        Ok(resp) => Ok(resp),
        Err(first) => {
            // Fall back to the newer reflection v1 service when v1alpha is
            // unimplemented / not found.
            let retry = rt.block_on(reflection_call_async(endpoint, REFLECTION_V1, request_bytes));
            retry.map_err(|_| first)
        }
    }
}

/// List services exposed by gRPC server reflection.
pub fn reflection_list_services(endpoint: &GrpcEndpoint) -> Result<Vec<String>> {
    let request = encode_reflection_request(7, "*");
    let resp = reflection_call(endpoint, &request)?;
    Ok(resp.services)
}

/// Fetch descriptor files for a symbol (service / message / method) via
/// reflection, recursively requesting missing dependencies.
pub fn reflection_file_containing_symbol(
    endpoint: &GrpcEndpoint,
    symbol: &str,
) -> Result<Vec<Vec<u8>>> {
    let mut collected: Vec<Vec<u8>> = Vec::new();
    let mut seen_files: HashSet<String> = HashSet::new();
    let mut queue: Vec<(u32, String)> = vec![(4, symbol.to_string())];
    let mut iterations = 0;
    while let Some((field, value)) = queue.pop() {
        iterations += 1;
        if iterations > 128 {
            break;
        }
        let request = encode_reflection_request(field, &value);
        let resp = reflection_call(endpoint, &request)?;
        for raw in resp.files {
            let parsed = crate::proto::parsed_file_from_descriptor(&raw)?;
            if !parsed.name.is_empty() && !seen_files.insert(parsed.name.clone()) {
                continue;
            }
            for dep in &parsed.imports {
                if dep.starts_with("google/protobuf/") || dep.starts_with("google/rpc/") {
                    continue;
                }
                if !seen_files.contains(dep) {
                    queue.push((3, dep.clone()));
                }
            }
            collected.push(raw);
        }
    }
    Ok(collected)
}

/// Fetch schemas for all services exposed by server reflection.
pub fn reflection_fetch_schema(endpoint: &GrpcEndpoint) -> Result<GrpcSchema> {
    let services = reflection_list_services(endpoint)?;
    let services: Vec<String> = services
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if services.is_empty() {
        return Err(err("服务反射未返回任何 service"));
    }
    let mut all_files: Vec<Vec<u8>> = Vec::new();
    let mut seen: HashSet<Vec<u8>> = HashSet::new();
    let mut last_error: Option<String> = None;
    for service in services.iter().take(32) {
        match reflection_file_containing_symbol(endpoint, service) {
            Ok(files) => {
                for file in files {
                    if seen.insert(file.clone()) {
                        all_files.push(file);
                    }
                }
            }
            Err(e) => last_error = Some(e.to_string()),
        }
    }
    if all_files.is_empty() {
        return Err(err(last_error.unwrap_or_else(|| "服务反射未返回描述符".into())));
    }
    schema_from_file_descriptors(&all_files)
}

/// Helper for UI: describe a method descriptor compactly.
pub fn method_info(service: &str, method: &MethodDescriptor) -> GrpcMethodInfo {
    GrpcMethodInfo {
        service: service.to_string(),
        name: method.name.clone(),
        full_path: method.full_path.clone(),
        input_type: method.input_type.clone(),
        output_type: method.output_type.clone(),
        client_streaming: method.client_streaming,
        server_streaming: method.server_streaming,
        kind: method.call_kind(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_normalization_handles_schemes_tls_and_ipv6() {
        let plain = normalize_endpoint(&GrpcEndpoint {
            target: "127.0.0.1:50051".into(),
            tls: false,
            ..Default::default()
        })
        .unwrap();
        assert!(!plain.tls);
        assert_eq!(plain.scheme, "http");
        assert_eq!(plain.authority, "127.0.0.1:50051");
        assert_eq!(plain.port, 50051);

        let implicit_tls = normalize_endpoint(&GrpcEndpoint {
            target: "api.example.com".into(),
            tls: true,
            ..Default::default()
        })
        .unwrap();
        assert!(implicit_tls.tls);
        assert_eq!(implicit_tls.port, 443);
        assert_eq!(implicit_tls.authority, "api.example.com");

        let scheme_overrides_toggle = normalize_endpoint(&GrpcEndpoint {
            target: "https://api.example.com:8443".into(),
            tls: false,
            ..Default::default()
        })
        .unwrap();
        assert!(scheme_overrides_toggle.tls);
        assert_eq!(scheme_overrides_toggle.port, 8443);
        assert_eq!(scheme_overrides_toggle.authority, "api.example.com:8443");

        let ipv6 = normalize_endpoint(&GrpcEndpoint {
            target: "[::1]:50055".into(),
            tls: false,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(ipv6.host, "::1");
        assert_eq!(ipv6.port, 50055);
        assert_eq!(ipv6.authority, "[::1]:50055");

        assert!(normalize_endpoint(&GrpcEndpoint {
            target: "   ".into(),
            ..Default::default()
        })
        .is_err());
    }

    #[test]
    fn request_headers_normalize_bin_metadata_and_skip_pseudo_headers() {
        assert_eq!(
            normalize_metadata_value("trace-bin", "hello")
                .unwrap()
                .to_str()
                .unwrap(),
            "aGVsbG8="
        );
        assert_eq!(
            normalize_metadata_value("trace-bin", "aGVsbG8=")
                .unwrap()
                .to_str()
                .unwrap(),
            "aGVsbG8="
        );
        let target = normalize_endpoint(&GrpcEndpoint {
            target: "127.0.0.1:50051".into(),
            tls: false,
            ..Default::default()
        })
        .unwrap();
        let request = build_request(
            &target,
            "/demo.Echo/Say",
            &[
                ("authorization".into(), "Bearer token".into()),
                (":path".into(), "/evil".into()),
                ("trace-bin".into(), "hello".into()),
            ],
            12_000,
            GrpcCompression::Gzip,
        )
        .unwrap();
        assert_eq!(request.uri().path(), "/demo.Echo/Say");
        assert_eq!(
            request.headers().get("authorization").unwrap(),
            "Bearer token"
        );
        assert_eq!(request.headers().get("trace-bin").unwrap(), "aGVsbG8=");
        assert_eq!(request.headers().get("grpc-timeout").unwrap(), "12000m");
        assert_eq!(request.headers().get("grpc-encoding").unwrap(), "gzip");
        assert_eq!(
            request.headers().get("grpc-accept-encoding").unwrap(),
            "gzip, deflate, zstd, snappy"
        );
        assert_eq!(
            request.headers().get("content-type").unwrap(),
            "application/grpc+proto"
        );
        let json_request = build_request(
            &target,
            "/demo.Echo/Say",
            &[("content-type".into(), "application/grpc+json".into())],
            1000,
            GrpcCompression::None,
        )
        .unwrap();
        assert_eq!(
            json_request.headers().get("content-type").unwrap(),
            "application/grpc+json"
        );
        let custom_request = build_request(
            &target,
            "/demo.Echo/Say",
            &[(
                "content-type".into(),
                "application/grpc+connect+json".into(),
            )],
            1000,
            GrpcCompression::None,
        )
        .unwrap();
        assert_eq!(
            custom_request.headers().get("content-type").unwrap(),
            "application/grpc+connect+json"
        );
        assert_eq!(GrpcCompression::from_id("zstd"), GrpcCompression::Zstd);
        assert_eq!(
            GrpcCompression::from_id("snappy"),
            GrpcCompression::Snappy
        );
        let snappy_request = build_request(
            &target,
            "/demo.Echo/Say",
            &[],
            1000,
            GrpcCompression::Snappy,
        )
        .unwrap();
        assert_eq!(
            snappy_request.headers().get("grpc-encoding").unwrap(),
            "snappy"
        );
        let zstd_request = build_request(
            &target,
            "/demo.Echo/Say",
            &[],
            1000,
            GrpcCompression::Zstd,
        )
        .unwrap();
        assert_eq!(
            zstd_request.headers().get("grpc-encoding").unwrap(),
            "zstd"
        );
        assert!(build_request(&target, "bad", &[], 1000, GrpcCompression::None).is_err());
    }
}
