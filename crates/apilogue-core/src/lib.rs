//! Apilogue core domain: request model, variable templating and request preparation.
//!
//! This crate is UI-free and has no network dependency so it can be reused by the
//! desktop app, CLI runner and tests.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

mod cookie;
mod curl;
mod digest;
mod dotenv;
mod format;
mod graphql;
mod graphql_sdl;
mod har;
mod hawk;
mod markdown;
mod model;
mod ntlm;
mod oauth;
mod oauth1;
mod openapi;
mod paste;
mod path;
mod postman;
mod postman_dump;
mod postman_env;
mod query;
mod runner_data;
mod sigv4;
mod snippets;
mod template;
mod xml;

pub use cookie::{
    build_cookie_header, cookies_for_url, default_cookie_path, is_valid_cookie_name,
    parse_set_cookie, prune_expired_cookies, store_cookie, Cookie,
};
pub use curl::{export_curl, parse_curl, CurlFormField, CurlRequest};
pub use digest::{
    build_digest_authorization, digest_cnonce, digest_uri, parse_digest_challenge,
    DigestAlgorithm, DigestChallenge, DigestCredentials,
};
pub use dotenv::{format_dotenv, parse_dotenv, DotEnvFile};
pub use format::{
    format_html, format_json, format_request_body, format_xml, minify_json, FormatError,
};
pub use graphql::{
    graphql_all_field_hints, graphql_field_hints, graphql_field_signature, graphql_payload,
    parse_graphql_introspection, validate_graphql_query, validate_graphql_query_with_schema,
    validate_graphql_variables, validate_graphql_variables_with_schema,
    GraphqlDirectiveArg, GraphqlDirectiveDef, GraphqlError,
    GraphqlErrorKind, GraphqlFieldHint, GraphqlSchema, GraphqlSchemaField, GraphqlSchemaType,
    GRAPHQL_INTROSPECTION_QUERY,
};
pub use graphql_sdl::parse_graphql_sdl;
pub use har::{looks_like_har, parse_har_document};
pub use hawk::{
    hawk_nonce, hawk_normalized_string, hawk_payload_hash, hawk_timestamp_now, sign_hawk,
    HawkCredentials,
};
pub use markdown::{parse_inline, parse_markdown, InlineSpan, MarkdownBlock, TableAlign};
pub use model::{
    guess_content_type, human_size, Body, FormField, KeyValue, Method, RequestSpec, StreamBody,
    StreamPart,
};
pub use xml::{
    parse_xml_document, validate_xml_document, XmlAttribute, XmlDocument, XmlElement,
};
pub use ntlm::{
    build_ntlm_type3, md4, ntlm_type1_message, ntlm_type3_message, parse_ntlm_type2,
    split_ntlm_identity, NtlmChallenge, NtlmCredentials,
};
pub use oauth::{
    build_oauth_authorization_code_token_request,
    build_oauth_authorization_code_token_request_pkce, build_oauth_authorization_url,
    build_oauth_authorization_url_pkce, build_oauth_device_authorization_request,
    build_oauth_device_token_request, build_oauth_token_request,
    classify_oauth_device_token_response, oauth_pkce_challenge_s256, oauth_pkce_pair,
    oauth_random_state, oauth_redirect_uri, oauth_token_needs_refresh,
    parse_oauth_callback_input, parse_oauth_device_authorization_response,
    parse_oauth_token_response, resolve_oauth_redirect_port, OAuthDeviceAuthorization,
    OAuthDeviceTokenPoll, OAuthPkce, OAuthTokenData, OAuthTokenRequest,
    OAUTH_DEFAULT_REDIRECT_PORT, OAUTH_DEVICE_CODE_GRANT_TYPE,
};
pub use oauth1::{
    oauth1_nonce, oauth1_timestamp_now, sign_oauth1, OAuth1Config,
};
pub use openapi::{parse_openapi_document, resolve_openapi_external_refs};
pub use paste::{
    detect_pasted_request, looks_like_curl_command, looks_like_http_message, PasteSource,
    PastedBody, PastedRequest,
};
pub use path::{
    encode_path_segment, extract_path_variables, substitute_path_variables,
};
pub use postman::{
    export_postman_collection, parse_postman_collection, PostmanAuth, PostmanBody,
    PostmanCollection, PostmanFormField, PostmanRequest, PostmanResponse, PostmanVariable,
};
pub use postman_dump::{looks_like_postman_dump, parse_postman_dump, PostmanDump};
pub use postman_env::{
    export_postman_environment, parse_postman_environment, PostmanEnvValue, PostmanEnvironment,
};
pub use runner_data::{
    parse_runner_data, parse_runner_data_file, RunnerData, RUNNER_DATA_MAX_ROWS,
};
pub use query::{build_url_with_query, parse_query, split_url};
pub use sigv4::{
    aws_sigv4_timestamp_now, sign_aws_sigv4, AwsSigV4Config,
};
pub use snippets::{generate_snippet, SnippetBody, SnippetLanguage, SnippetRequest};
pub use template::{dynamic_value, resolve_template, TemplateResult};

/* ----------------------------- prepared request ----------------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// In-memory request body bytes. `None` when [`stream_body`] is set or the
    /// request has no body.
    pub body: Option<Vec<u8>>,
    /// REQ-26: lazily-streamed file / multipart body (populated when
    /// `RequestSpec.stream_files` is true).
    pub stream_body: Option<StreamBody>,
    /// RES-13: when true, the HTTP transport probes DNS / TCP / TLS timings
    /// and reports a segmented `NetworkTimeline`. Off by default so library
    /// callers and tests do not pay for an extra connection probe.
    pub collect_timeline: bool,
    pub timeout: Duration,
    pub follow_redirects: bool,
    pub max_redirects: usize,
    pub verify_tls: bool,
    pub proxy: Option<String>,
    /// Comma-separated proxy bypass rules appended to `NO_PROXY` (SEC-02).
    pub proxy_bypass: Option<String>,
    pub http_version: String,
    /// Path to a custom root CA bundle in PEM format (SEC-04).
    pub ca_cert_path: Option<String>,
    /// Path to a client certificate: PKCS#12 (`.p12` / `.pfx`) or a combined
    /// PEM file with certificate blocks + one PKCS#8 private key (SEC-04).
    pub client_cert_path: Option<String>,
    /// Password for the PKCS#12 client certificate (SEC-04).
    pub client_cert_password: Option<String>,
    /// REQ-13: credentials for HTTP Digest 401 challenge retry.
    pub digest_auth: Option<DigestCredentials>,
    /// REQ-13: credentials for NTLMv2 401 handshake handled by the transport.
    pub ntlm_auth: Option<NtlmCredentials>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareError {
    EmptyUrl,
    InvalidUrl { url: String, reason: String },
    UnsupportedScheme { scheme: String },
    InvalidHeader { name: String },
    InvalidTimeout,
    /// A file field / binary body has no path selected.
    EmptyFile { field: String },
    /// A file field / binary body path could not be read.
    FileRead { path: String, reason: String },
    /// A GraphQL query or variables payload failed validation.
    InvalidGraphQL { message: String },
    /// AWS Signature Version 4 signing failed (REQ-13).
    InvalidAwsSigV4 { message: String },
    /// OAuth 1.0a signing failed (REQ-13).
    InvalidOAuth1 { message: String },
    /// Hawk authentication signing failed (REQ-13).
    InvalidHawk { message: String },
}

impl fmt::Display for PrepareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrepareError::EmptyUrl => write!(f, "请求 URL 不能为空"),
            PrepareError::InvalidUrl { url, reason } => {
                write!(f, "URL 无效：`{url}`（{reason}）")
            }
            PrepareError::UnsupportedScheme { scheme } => write!(
                f,
                "已拦截危险协议 `{scheme}://`（SEC-09）：默认仅允许 http / https 请求；如确需测试，请在「设置 → 代理与网络」开启「允许非 http / https 协议（不推荐）」"
            ),
            PrepareError::InvalidHeader { name } => {
                write!(f, "Header 名称非法：`{name}`")
            }
            PrepareError::InvalidTimeout => write!(f, "超时时间必须大于 0"),
            PrepareError::EmptyFile { field } => {
                write!(f, "文件字段 `{field}` 未选择文件，请填写或选择文件路径")
            }
            PrepareError::FileRead { path, reason } => {
                write!(f, "无法读取文件 `{path}`：{reason}")
            }
            PrepareError::InvalidGraphQL { message } => {
                write!(f, "GraphQL 请求错误：{message}")
            }
            PrepareError::InvalidAwsSigV4 { message } => {
                write!(f, "AWS SigV4 签名错误：{message}")
            }
            PrepareError::InvalidOAuth1 { message } => {
                write!(f, "OAuth 1.0a 签名错误：{message}")
            }
            PrepareError::InvalidHawk { message } => {
                write!(f, "Hawk 认证错误：{message}")
            }
        }
    }
}

impl std::error::Error for PrepareError {}

const DEFAULT_TIMEOUT_MS: u64 = 30_000;

/// Files larger than this emit a "large body file" warning during `prepare`
/// (REQ-25). They are still read into memory as before.
pub const LARGE_BODY_FILE_WARN_BYTES: u64 = 25 * 1024 * 1024;

/// REQ-25: build a readable warning when a request body file exceeds
/// [`LARGE_BODY_FILE_WARN_BYTES`]. Returns `None` for smaller files.
pub fn large_file_warning(subject: &str, path: &str, size: u64) -> Option<String> {
    if size <= LARGE_BODY_FILE_WARN_BYTES {
        return None;
    }
    Some(format!(
        "{subject}：文件 `{path}` 较大（{}），已完整读入内存，上传可能较慢或失败",
        human_size(usize::try_from(size).unwrap_or(usize::MAX))
    ))
}

/// SEC-09: return the lower-cased scheme of `url` when it is anything other
/// than `http` / `https` (`file`, `data`, `javascript`, `ftp`, ...). Returns
/// `None` for http/https URLs or unparseable input (which [`prepare`] reports
/// as an invalid URL instead).
pub fn restricted_url_scheme(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let scheme = parsed.scheme().to_ascii_lowercase();
    if scheme == "http" || scheme == "https" {
        None
    } else {
        Some(scheme)
    }
}

/// Resolve a template and append readable warnings for undefined variables and
/// cyclic variable references (ENV-12).
fn resolve_and_warn(
    input: &str,
    vars: &BTreeMap<String, String>,
    label: &str,
    warnings: &mut Vec<String>,
) -> TemplateResult {
    let resolved = resolve_template(input, vars);
    for v in &resolved.missing {
        warnings.push(format!("{label} `{v}` 未定义"));
    }
    for cycle in &resolved.cycles {
        let line = format!("{label}存在循环引用：{}", cycle.join(" → "));
        if !warnings.contains(&line) {
            warnings.push(line);
        }
    }
    resolved
}

/// Resolve `{{variables}}` and validate a request, returning the concrete request
/// plus warnings for undefined variables and cyclic references (which are kept
/// verbatim, per ENV-12).
pub fn prepare(
    request: &RequestSpec,
    vars: &BTreeMap<String, String>,
) -> Result<(PreparedRequest, Vec<String>), PrepareError> {
    let mut warnings: Vec<String> = Vec::new();

    let url_tpl = request.url.trim();
    let resolved = resolve_and_warn(url_tpl, vars, "URL 中的变量", &mut warnings);
    if resolved.text.trim().is_empty() {
        return Err(PrepareError::EmptyUrl);
    }
    let parsed = url::Url::parse(resolved.text.trim()).map_err(|e| PrepareError::InvalidUrl {
        url: resolved.text.clone(),
        reason: e.to_string(),
    })?;
    match parsed.scheme() {
        "http" | "https" => {
            if parsed.host_str().is_none() {
                return Err(PrepareError::InvalidUrl {
                    url: resolved.text.clone(),
                    reason: "缺少主机名".into(),
                });
            }
        }
        other if request.allow_dangerous_protocols => {
            warnings.push(format!(
                "SEC-09：已显式允许非 http / https 协议 `{other}://`；底层 HTTP 客户端仍只支持 http / https，实际发送会被拒绝"
            ));
        }
        other => {
            return Err(PrepareError::UnsupportedScheme {
                scheme: other.to_string(),
            })
        }
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for kv in &request.headers {
        if !kv.enabled {
            continue;
        }
        let name_res = resolve_and_warn(
            kv.name.trim(),
            vars,
            "Header 名中的变量",
            &mut warnings,
        );
        let name = name_res.text.trim().to_string();
        if name.is_empty() {
            continue;
        }
        if !is_valid_header_name(&name) {
            return Err(PrepareError::InvalidHeader { name });
        }
        let value_label = format!("Header `{name}` 中的变量");
        let value_res = resolve_and_warn(&kv.value, vars, &value_label, &mut warnings);
        headers.push((name, value_res.text));
    }

    let has_content_type = |headers: &[(String, String)]| {
        headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
    };

    let (body, stream_body) = match &request.body {
        None => (None, None),
        Some(Body::Raw {
            content_type,
            content,
        }) => {
            let resolved_body = resolve_and_warn(content, vars, "请求体中的变量", &mut warnings);
            if !has_content_type(&headers) {
                headers.push(("Content-Type".to_string(), content_type.clone()));
            }
            (Some(resolved_body.text.into_bytes()), None)
        }
        Some(Body::FormData { fields }) => {
            if request.stream_files {
                let (stream, boundary) = build_stream_multipart(fields, vars, &mut warnings)?;
                if !has_content_type(&headers) {
                    headers.push((
                        "Content-Type".to_string(),
                        format!("multipart/form-data; boundary={boundary}"),
                    ));
                }
                (None, Some(stream))
            } else {
                let (bytes, boundary) = build_multipart(fields, vars, &mut warnings)?;
                if !has_content_type(&headers) {
                    headers.push((
                        "Content-Type".to_string(),
                        format!("multipart/form-data; boundary={boundary}"),
                    ));
                }
                (Some(bytes), None)
            }
        }
        Some(Body::UrlEncoded { fields }) => {
            let mut serializer = url::form_urlencoded::Serializer::new(String::new());
            for field in fields {
                if !field.enabled {
                    continue;
                }
                let name_res = resolve_and_warn(
                    field.name.trim(),
                    vars,
                    "表单字段名中的变量",
                    &mut warnings,
                );
                let name = name_res.text.trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let value_label = format!("表单字段 `{name}` 中的变量");
                let value_res = resolve_and_warn(&field.value, vars, &value_label, &mut warnings);
                serializer.append_pair(&name, &value_res.text);
            }
            if !has_content_type(&headers) {
                headers.push((
                    "Content-Type".to_string(),
                    "application/x-www-form-urlencoded".to_string(),
                ));
            }
            (Some(serializer.finish().into_bytes()), None)
        }
        Some(Body::Binary { path, content_type }) => {
            let resolved_path = resolve_and_warn(
                path.trim(),
                vars,
                "文件路径中的变量",
                &mut warnings,
            );
            let path_text = resolved_path.text.trim().to_string();
            if path_text.is_empty() {
                return Err(PrepareError::EmptyFile {
                    field: "binary".to_string(),
                });
            }
            if !has_content_type(&headers) {
                let ctype = if content_type.trim().is_empty() {
                    guess_content_type(&path_text).to_string()
                } else {
                    content_type.clone()
                };
                headers.push(("Content-Type".to_string(), ctype));
            }
            if request.stream_files {
                let meta = std::fs::metadata(&path_text).map_err(|e| {
                    PrepareError::FileRead {
                        path: path_text.clone(),
                        reason: e.to_string(),
                    }
                })?;
                if !meta.is_file() {
                    return Err(PrepareError::FileRead {
                        path: path_text.clone(),
                        reason: "不是有效的文件路径".to_string(),
                    });
                }
                if let Some(warning) = streaming_large_file_warning(
                    "二进制请求体",
                    &path_text,
                    meta.len(),
                ) {
                    warnings.push(warning);
                }
                let stream = StreamBody {
                    parts: vec![StreamPart::File {
                        path: path_text.clone(),
                        len: meta.len(),
                    }],
                    total_len: meta.len(),
                };
                (None, Some(stream))
            } else {
                if let Ok(meta) = std::fs::metadata(&path_text) {
                    if let Some(warning) =
                        large_file_warning("二进制请求体", &path_text, meta.len())
                    {
                        warnings.push(warning);
                    }
                }
                let bytes = std::fs::read(&path_text).map_err(|e| PrepareError::FileRead {
                    path: path_text.clone(),
                    reason: e.to_string(),
                })?;
                (Some(bytes), None)
            }
        }
        Some(Body::GraphQL { query, variables }) => {
            let resolved_query =
                resolve_and_warn(query, vars, "GraphQL Query 中的变量", &mut warnings);
            let resolved_variables = resolve_and_warn(
                variables,
                vars,
                "GraphQL Variables 中的变量",
                &mut warnings,
            );
            let payload = graphql_payload(&resolved_query.text, &resolved_variables.text)
                .map_err(|message| PrepareError::InvalidGraphQL { message })?;
            if !has_content_type(&headers) {
                headers.push(("Content-Type".to_string(), "application/json".to_string()));
            }
            (Some(payload.into_bytes()), None)
        }
    };

    let timeout_ms = request.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    if timeout_ms == 0 {
        return Err(PrepareError::InvalidTimeout);
    }

    if let Some(config) = &request.aws_sigv4 {
        if stream_body.is_some() {
            return Err(PrepareError::InvalidAwsSigV4 {
                message: "流式上传请求体暂不支持 AWS SigV4 签名".into(),
            });
        }
        let timestamp = aws_sigv4_timestamp_now();
        sign_aws_sigv4(
            request.method.as_str(),
            parsed.as_str(),
            &mut headers,
            body.as_deref().unwrap_or(&[]),
            config,
            &timestamp,
        )
        .map_err(|message| PrepareError::InvalidAwsSigV4 { message })?;
    }
    if let Some(config) = &request.oauth1 {
        if stream_body.is_some() {
            return Err(PrepareError::InvalidOAuth1 {
                message: "流式上传请求体暂不支持 OAuth 1.0a 签名".into(),
            });
        }
        let timestamp = oauth1_timestamp_now();
        let nonce = oauth1_nonce();
        sign_oauth1(
            request.method.as_str(),
            parsed.as_str(),
            &mut headers,
            body.as_deref(),
            config,
            &timestamp,
            &nonce,
        )
        .map_err(|message| PrepareError::InvalidOAuth1 { message })?;
    }
    if let Some(config) = &request.hawk_auth {
        if stream_body.is_some() {
            return Err(PrepareError::InvalidHawk {
                message: "流式上传请求体暂不支持 Hawk 认证".into(),
            });
        }
        let timestamp = hawk_timestamp_now();
        let nonce = hawk_nonce();
        sign_hawk(
            request.method.as_str(),
            parsed.as_str(),
            &mut headers,
            body.as_deref(),
            config,
            &timestamp,
            &nonce,
        )
        .map_err(|message| PrepareError::InvalidHawk { message })?;
    }

    Ok((
        PreparedRequest {
            method: request.method,
            url: parsed.to_string(),
            headers,
            body,
            stream_body,
            collect_timeline: false,
            timeout: Duration::from_millis(timeout_ms),
            follow_redirects: request.follow_redirects,
            max_redirects: request.max_redirects.clamp(1, 50),
            verify_tls: request.verify_tls,
            proxy: request
                .proxy
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string),
            proxy_bypass: request
                .proxy_bypass
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string),
            http_version: match request.http_version.as_str() {
                "http1" => "http1".to_string(),
                "http2" => "http2".to_string(),
                "http3" => "http3".to_string(),
                _ => "auto".to_string(),
            },
            ca_cert_path: None,
            client_cert_path: None,
            client_cert_password: None,
            digest_auth: request.digest_auth.clone(),
            ntlm_auth: request.ntlm_auth.clone(),
        },
        warnings,
    ))
}

struct MultipartPart {
    name: String,
    filename: Option<String>,
    content_type: Option<String>,
    bytes: Vec<u8>,
}

/// Build a deterministic `multipart/form-data` payload. The boundary is derived
/// from the part contents so identical inputs always produce identical bytes.
fn build_multipart(
    fields: &[FormField],
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<(Vec<u8>, String), PrepareError> {
    let mut parts: Vec<MultipartPart> = Vec::new();
    for field in fields {
        if !field.enabled {
            continue;
        }
        let name_res = resolve_and_warn(
            field.name.trim(),
            vars,
            "表单字段名中的变量",
            warnings,
        );
        let name = name_res.text.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let label = if field.is_file {
            "文件字段"
        } else {
            "表单字段"
        };
        let value_label = format!("{label} `{name}` 中的变量");
        let value_res = resolve_and_warn(&field.value, vars, &value_label, warnings);
        if field.is_file {
            let path = value_res.text.trim();
            if path.is_empty() {
                warnings.push(format!("文件字段 `{name}` 未选择文件，已忽略"));
                continue;
            }
            if let Ok(meta) = std::fs::metadata(path) {
                if let Some(warning) = large_file_warning(
                    &format!("文件字段 `{name}`"),
                    path,
                    meta.len(),
                ) {
                    warnings.push(warning);
                }
            }
            let bytes = std::fs::read(path).map_err(|e| PrepareError::FileRead {
                path: path.to_string(),
                reason: e.to_string(),
            })?;
            let filename = std::path::Path::new(path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "file".to_string());
            parts.push(MultipartPart {
                name,
                filename: Some(filename),
                content_type: Some(guess_content_type(path).to_string()),
                bytes,
            });
        } else {
            parts.push(MultipartPart {
                name,
                filename: None,
                content_type: None,
                bytes: value_res.text.into_bytes(),
            });
        }
    }

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in &parts {
        for b in part
            .name
            .bytes()
            .chain(part.filename.iter().flat_map(|f| f.bytes()))
            .chain(part.bytes.iter().copied())
        {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    let boundary = format!("----ApilogueFormBoundary{hash:016x}");
    let mut out: Vec<u8> = Vec::new();
    let safe = |s: &str| s.replace('"', "\\\"").replace(['\r', '\n'], " ");
    for part in &parts {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        let name = safe(&part.name);
        match &part.filename {
            Some(filename) => {
                out.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\n",
                        safe(filename)
                    )
                    .as_bytes(),
                );
                let ctype = part
                    .content_type
                    .as_deref()
                    .unwrap_or("application/octet-stream");
                out.extend_from_slice(format!("Content-Type: {ctype}\r\n\r\n").as_bytes());
            }
            None => {
                out.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                );
            }
        }
        out.extend_from_slice(&part.bytes);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    Ok((out, boundary))
}

/// REQ-26: warning used when a large file is streamed from disk rather than
/// loaded into memory.
fn streaming_large_file_warning(subject: &str, path: &str, size: u64) -> Option<String> {
    if size <= LARGE_BODY_FILE_WARN_BYTES {
        return None;
    }
    Some(format!(
        "{subject}：文件 `{path}` 较大（{}），将使用流式上传（不整文件读入内存，可查看进度并取消）",
        human_size(usize::try_from(size).unwrap_or(usize::MAX))
    ))
}

/// REQ-26: build a streaming `multipart/form-data` envelope. Text parts are
/// kept as bytes; file parts are referenced by path + length so the transport
/// can read them lazily in chunks without loading the whole file.
fn build_stream_multipart(
    fields: &[FormField],
    vars: &BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) -> Result<(StreamBody, String), PrepareError> {
    enum Source {
        Bytes(Vec<u8>),
        File { path: String, len: u64 },
    }
    struct PendingPart {
        name: String,
        filename: Option<String>,
        content_type: Option<String>,
        source: Source,
    }

    let mut pending: Vec<PendingPart> = Vec::new();
    for field in fields {
        if !field.enabled {
            continue;
        }
        let name_res = resolve_and_warn(
            field.name.trim(),
            vars,
            "表单字段名中的变量",
            warnings,
        );
        let name = name_res.text.trim().to_string();
        if name.is_empty() {
            continue;
        }
        let label = if field.is_file {
            "文件字段"
        } else {
            "表单字段"
        };
        let value_label = format!("{label} `{name}` 中的变量");
        let value_res = resolve_and_warn(&field.value, vars, &value_label, warnings);
        if field.is_file {
            let path = value_res.text.trim();
            if path.is_empty() {
                warnings.push(format!("文件字段 `{name}` 未选择文件，已忽略"));
                continue;
            }
            let meta = std::fs::metadata(path).map_err(|e| PrepareError::FileRead {
                path: path.to_string(),
                reason: e.to_string(),
            })?;
            if !meta.is_file() {
                return Err(PrepareError::FileRead {
                    path: path.to_string(),
                    reason: "不是有效的文件路径".to_string(),
                });
            }
            if let Some(warning) = streaming_large_file_warning(
                &format!("文件字段 `{name}`"),
                path,
                meta.len(),
            ) {
                warnings.push(warning);
            }
            let filename = std::path::Path::new(path)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "file".to_string());
            pending.push(PendingPart {
                name,
                filename: Some(filename),
                content_type: Some(guess_content_type(path).to_string()),
                source: Source::File {
                    path: path.to_string(),
                    len: meta.len(),
                },
            });
        } else {
            pending.push(PendingPart {
                name,
                filename: None,
                content_type: None,
                source: Source::Bytes(value_res.text.into_bytes()),
            });
        }
    }

    fn fnv_feed(hash: &mut u64, bytes: &[u8]) {
        for &b in bytes {
            *hash ^= b as u64;
            *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in &pending {
        fnv_feed(&mut hash, part.name.as_bytes());
        if let Some(filename) = &part.filename {
            fnv_feed(&mut hash, filename.as_bytes());
        }
        match &part.source {
            Source::Bytes(bytes) => fnv_feed(&mut hash, bytes),
            Source::File { path, len } => {
                fnv_feed(&mut hash, path.as_bytes());
                fnv_feed(&mut hash, &len.to_le_bytes());
            }
        }
    }
    let boundary = format!("----ApilogueFormBoundary{hash:016x}");
    let safe = |s: &str| s.replace('"', "\\\"").replace(['\r', '\n'], " ");
    let mut parts: Vec<StreamPart> = Vec::new();
    let mut total_len: u64 = 0;
    for part in pending {
        let mut header: Vec<u8> = Vec::new();
        header.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        let name = safe(&part.name);
        match &part.filename {
            Some(filename) => {
                header.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\n",
                        safe(filename)
                    )
                    .as_bytes(),
                );
                let ctype = part
                    .content_type
                    .as_deref()
                    .unwrap_or("application/octet-stream");
                header.extend_from_slice(format!("Content-Type: {ctype}\r\n\r\n").as_bytes());
            }
            None => {
                header.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                );
            }
        }
        total_len += header.len() as u64;
        parts.push(StreamPart::Bytes(header));
        match part.source {
            Source::Bytes(bytes) => {
                total_len += bytes.len() as u64;
                parts.push(StreamPart::Bytes(bytes));
            }
            Source::File { path, len } => {
                total_len += len;
                parts.push(StreamPart::File { path, len });
            }
        }
        total_len += 2;
        parts.push(StreamPart::Bytes(b"\r\n".to_vec()));
    }
    let closing = format!("--{boundary}--\r\n").into_bytes();
    total_len += closing.len() as u64;
    parts.push(StreamPart::Bytes(closing));
    Ok((
        StreamBody {
            parts,
            total_len,
        },
        boundary,
    ))
}

fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

/* ----------------------------- built-in demo data ----------------------------- */

/// JSON request body shown in the workspace design (01).
pub const DEFAULT_BODY_JSON: &str = r#"{
  "name": "林知夏",
  "email": "zhixia@example.com",
  "role": "admin",
  "tags": ["internal", "beta"],
  "notify": true
}"#;

/// Variables of the built-in "开发环境" (mirrors screen 02).
pub fn default_variables() -> BTreeMap<String, String> {
    let mut vars = BTreeMap::new();
    vars.insert("base_url".into(), "https://api.apilogue.dev".into());
    vars.insert("api_version".into(), "v1".into());
    vars.insert("token".into(), "dev-token-demo".into());
    vars.insert("tenant_id".into(), "acme-labs".into());
    vars
}

/// The request opened in the workspace design (01): POST {{base_url}}/v1/users.
pub fn default_request() -> RequestSpec {
    RequestSpec::new(Method::Post, "{{base_url}}/{{api_version}}/users")
        .with_header("Accept", "application/json")
        .with_header("X-Tenant-Id", "{{tenant_id}}")
        .with_json_body(DEFAULT_BODY_JSON)
        .with_timeout_ms(30_000)
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_replaces_known_and_keeps_unknown_verbatim() {
        let vars = BTreeMap::from([
            ("base_url".to_string(), "https://api.example.com".to_string()),
            ("api_version".to_string(), "v2".to_string()),
        ]);
        let r = resolve_template("{{base_url}}/{{ api_version }}/{{missing}}/{{missing}}", &vars);
        assert_eq!(r.text, "https://api.example.com/v2/{{missing}}/{{missing}}");
        assert_eq!(r.missing, vec!["missing".to_string()]);
    }

    #[test]
    fn template_handles_plain_text_and_unclosed_braces() {
        let vars = BTreeMap::new();
        assert_eq!(resolve_template("no vars here", &vars).text, "no vars here");
        let r = resolve_template("prefix {{oops", &vars);
        assert_eq!(r.text, "prefix {{oops");
        assert!(r.missing.is_empty());
        let r = resolve_template("{{}}", &vars);
        assert_eq!(r.text, "{{}}");
        assert!(r.missing.is_empty());
    }

    #[test]
    fn template_does_not_treat_keys_as_placeholders() {
        let vars = BTreeMap::from([("name".to_string(), "Apilogue".to_string())]);
        let r = resolve_template(r#"{"name": "{{name}}"}"#, &vars);
        assert_eq!(r.text, r#"{"name": "Apilogue"}"#);
        assert!(r.missing.is_empty());
    }

    #[test]
    fn prepare_resolves_url_headers_and_body() {
        let vars = BTreeMap::from([
            ("base".to_string(), "https://api.example.com".to_string()),
            ("tenant".to_string(), "acme".to_string()),
            ("who".to_string(), "林知夏".to_string()),
        ]);
        let req = RequestSpec::new(Method::Post, "{{base}}/v1/users")
            .with_header("X-Tenant", "{{tenant}}")
            .with_json_body(r#"{"name":"{{who}}"}"#);
        let (prepared, warnings) = prepare(&req, &vars).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(prepared.method, Method::Post);
        assert_eq!(prepared.url, "https://api.example.com/v1/users");
        assert_eq!(
            prepared.headers,
            vec![
                ("X-Tenant".to_string(), "acme".to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
            ]
        );
        assert_eq!(
            String::from_utf8(prepared.body.unwrap()).unwrap(),
            r#"{"name":"林知夏"}"#
        );
        assert_eq!(prepared.timeout, Duration::from_millis(30_000));
        assert!(prepared.follow_redirects, "redirects are followed by default");
    }

    #[test]
    fn prepare_graphql_body_builds_json_payload_and_reports_errors() {
        let vars = BTreeMap::from([
            ("user_id".to_string(), "usr-42".to_string()),
            ("base".to_string(), "https://api.example.com".to_string()),
        ]);
        let mut req = RequestSpec::new(Method::Post, "{{base}}/graphql");
        req.body = Some(Body::GraphQL {
            query: "query User($id: ID!) { user(id: $id) { id } }".into(),
            variables: "{\"id\": \"{{user_id}}\"}".into(),
        });
        let (prepared, warnings) = prepare(&req, &vars).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(prepared.method, Method::Post);
        assert_eq!(prepared.url, "https://api.example.com/graphql");
        assert!(prepared
            .headers
            .contains(&("Content-Type".to_string(), "application/json".to_string())));
        let body: serde_json::Value =
            serde_json::from_slice(prepared.body.as_ref().unwrap()).unwrap();
        assert_eq!(
            body["query"],
            "query User($id: ID!) { user(id: $id) { id } }"
        );
        assert_eq!(body["variables"]["id"], "usr-42");

        // Empty variables omits the variables key; an existing Content-Type wins.
        let mut no_vars = RequestSpec::new(Method::Post, "https://api.example.com/graphql")
            .with_header("Content-Type", "application/json; charset=utf-8");
        no_vars.body = Some(Body::GraphQL {
            query: "{ viewer { login } }".into(),
            variables: "  ".into(),
        });
        let (prepared, _) = prepare(&no_vars, &BTreeMap::new()).unwrap();
        let body: serde_json::Value =
            serde_json::from_slice(prepared.body.as_ref().unwrap()).unwrap();
        assert!(body.get("variables").is_none());
        assert_eq!(
            prepared.headers,
            vec![(
                "Content-Type".to_string(),
                "application/json; charset=utf-8".to_string()
            )]
        );

        // Syntax errors are reported as readable PrepareError messages.
        let mut bad_query = RequestSpec::new(Method::Post, "https://api.example.com/graphql");
        bad_query.body = Some(Body::GraphQL {
            query: "query { user {".into(),
            variables: String::new(),
        });
        let err = prepare(&bad_query, &BTreeMap::new()).unwrap_err();
        assert!(err.to_string().contains("GraphQL 请求错误"));
        let mut bad_vars = RequestSpec::new(Method::Post, "https://api.example.com/graphql");
        bad_vars.body = Some(Body::GraphQL {
            query: "{ viewer { login } }".into(),
            variables: "[1,2]".into(),
        });
        let err = prepare(&bad_vars, &BTreeMap::new()).unwrap_err();
        assert!(err.to_string().contains("Variables 必须是 JSON 对象"));
    }

    #[test]
    fn prepare_propagates_timeout_and_redirect_setting() {
        let req = RequestSpec::new(Method::Get, "https://example.com/")
            .with_timeout_ms(1500)
            .with_follow_redirects(false);
        let (prepared, warnings) = prepare(&req, &BTreeMap::new()).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(prepared.timeout, Duration::from_millis(1500));
        assert!(!prepared.follow_redirects);
    }

    #[test]
    fn prepare_propagates_network_settings_and_clamps_redirects() {
        let mut req = RequestSpec::new(Method::Get, "https://example.com/");
        req.max_redirects = 0;
        req.verify_tls = false;
        req.proxy = Some("  http://127.0.0.1:7890  ".into());
        req.http_version = "http2".into();
        let (prepared, _) = prepare(&req, &BTreeMap::new()).unwrap();
        assert_eq!(prepared.max_redirects, 1);
        assert!(!prepared.verify_tls);
        assert_eq!(prepared.proxy.as_deref(), Some("http://127.0.0.1:7890"));
        assert_eq!(prepared.http_version, "http2");
        req.http_version = "http3".into();
        let (prepared_h3, _) = prepare(&req, &BTreeMap::new()).unwrap();
        assert_eq!(prepared_h3.http_version, "http3");

        let mut high = RequestSpec::new(Method::Get, "https://example.com/");
        high.max_redirects = 99;
        high.proxy = Some("   ".into());
        high.http_version = "bogus".into();
        let (prepared, _) = prepare(&high, &BTreeMap::new()).unwrap();
        assert_eq!(prepared.max_redirects, 50);
        assert!(prepared.verify_tls);
        assert_eq!(prepared.proxy, None);
        assert_eq!(prepared.http_version, "auto");
    }

    #[test]
    fn prepare_keeps_existing_content_type_and_skips_disabled_headers() {
        let req = RequestSpec::new(Method::Put, "https://example.com/a")
            .with_header("content-type", "application/vnd.custom+json")
            .with_header("X-Off", "1")
            .disabled_header("X-Off")
            .with_json_body("{}");
        let (prepared, _) = prepare(&req, &BTreeMap::new()).unwrap();
        assert_eq!(
            prepared.headers,
            vec![("content-type".to_string(), "application/vnd.custom+json".to_string())]
        );
        assert_eq!(prepared.method, Method::Put);
    }

    #[test]
    fn prepare_rejects_bad_input() {
        let vars = BTreeMap::from([("base".to_string(), "https://api.example.com".to_string())]);

        assert_eq!(
            prepare(&RequestSpec::new(Method::Get, "   "), &vars).unwrap_err(),
            PrepareError::EmptyUrl
        );
        assert!(matches!(
            prepare(&RequestSpec::new(Method::Get, "http://[broken"), &vars).unwrap_err(),
            PrepareError::InvalidUrl { .. }
        ));
        assert_eq!(
            prepare(&RequestSpec::new(Method::Get, "https://example.com").with_timeout_ms(0), &vars)
                .unwrap_err(),
            PrepareError::InvalidTimeout
        );
    }

    #[test]
    fn prepare_rejects_unresolved_host_variable_and_file_scheme() {
        let empty = BTreeMap::new();
        let err = prepare(&RequestSpec::new(Method::Get, "{{base_url}}/x"), &empty).unwrap_err();
        assert!(matches!(err, PrepareError::InvalidUrl { .. }), "got {err:?}");

        let err = prepare(&RequestSpec::new(Method::Get, "file:///etc/passwd"), &empty).unwrap_err();
        assert_eq!(err, PrepareError::UnsupportedScheme { scheme: "file".into() });
        // SEC-09: readable Chinese error mentions the blocked scheme + opt-in hint.
        let message = err.to_string();
        assert!(message.contains("已拦截危险协议 `file://`"), "message={message}");
        assert!(message.contains("SEC-09"), "message={message}");
        assert!(message.contains("允许非 http / https 协议"), "message={message}");
        let data_err = prepare(&RequestSpec::new(Method::Get, "data:text/plain,hello"), &empty)
            .unwrap_err();
        assert_eq!(
            data_err,
            PrepareError::UnsupportedScheme { scheme: "data".into() }
        );

        // SEC-09: explicit opt-in lets restricted schemes pass prepare with a warning.
        let mut allowed = RequestSpec::new(Method::Get, "file:///C:/Windows/win.ini");
        allowed.allow_dangerous_protocols = true;
        let (prepared, warnings) = prepare(&allowed, &empty).unwrap();
        assert!(prepared.url.starts_with("file:///"), "url={}", prepared.url);
        assert!(warnings.iter().any(|w| w.contains("SEC-09")), "warnings={warnings:?}");
        let mut allowed_data = RequestSpec::new(Method::Get, "data:text/plain,hello");
        allowed_data.allow_dangerous_protocols = true;
        let (prepared, warnings) = prepare(&allowed_data, &empty).unwrap();
        assert!(prepared.url.starts_with("data:"), "url={}", prepared.url);
        assert!(warnings.iter().any(|w| w.contains("SEC-09")));

        // restricted_url_scheme helper (used by http / script / app guards).
        assert_eq!(restricted_url_scheme("https://example.com/x"), None);
        assert_eq!(restricted_url_scheme("HTTP://example.com"), None);
        assert_eq!(
            restricted_url_scheme("file:///etc/passwd"),
            Some("file".into())
        );
        assert_eq!(
            restricted_url_scheme("data:text/plain,hi"),
            Some("data".into())
        );
        assert_eq!(
            restricted_url_scheme("javascript:alert(1)"),
            Some("javascript".into())
        );
        assert_eq!(restricted_url_scheme("not a url"), None);

        let err = prepare(
            &RequestSpec::new(Method::Get, "https://example.com").with_header("Bad Header", "1"),
            &empty,
        )
        .unwrap_err();
        assert_eq!(err, PrepareError::InvalidHeader { name: "Bad Header".into() });
    }

    #[test]
    fn prepare_warns_for_missing_variables_in_path_and_body() {
        let vars = BTreeMap::from([("base".to_string(), "https://example.com".to_string())]);
        let req = RequestSpec::new(Method::Post, "{{base}}/{{api_version}}")
            .with_json_body(r#"{"who":"{{who}}"}"#);
        let (prepared, warnings) = prepare(&req, &vars).unwrap();
        assert_eq!(warnings.len(), 2);
        assert!(warnings.iter().any(|w| w.contains("api_version")));
        assert!(warnings.iter().any(|w| w.contains("who")));
        // Unresolved placeholders stay verbatim in the template but are percent-encoded by URL normalization.
        assert_eq!(prepared.url, "https://example.com/%7B%7Bapi_version%7D%7D");
        assert!(String::from_utf8(prepared.body.unwrap()).unwrap().contains("{{who}}"));
    }

    #[test]
    fn prepare_expands_nested_variables_and_encodes_url_after_replacement() {
        let vars = BTreeMap::from([
            ("base".to_string(), "https://example.com".to_string()),
            ("version".to_string(), "v1".to_string()),
            ("base_url".to_string(), "{{base}}/{{version}}".to_string()),
            ("segment".to_string(), "林知夏 x".to_string()),
            ("escaped".to_string(), "a%2Fb%20c".to_string()),
            ("query".to_string(), "hello world 中文".to_string()),
            ("newline".to_string(), "line1\nline2".to_string()),
        ]);
        let mut req = RequestSpec::new(
            Method::Post,
            "{{base_url}}/users/{{segment}}/{{escaped}}?q={{query}}",
        )
        .with_header("X-Note", "{{newline}}");
        req.body = Some(Body::Raw {
            content_type: "text/plain".to_string(),
            content: "{{newline}}".to_string(),
        });
        let (prepared, warnings) = prepare(&req, &vars).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        // Recursive expansion runs first, then URL parsing encodes spaces / non-ASCII once
        // while existing %XX escapes stay untouched. Query separators are not re-escaped.
        assert_eq!(
            prepared.url,
            "https://example.com/v1/users/%E6%9E%97%E7%9F%A5%E5%A4%8F%20x/a%2Fb%20c?q=hello%20world%20%E4%B8%AD%E6%96%87"
        );
        let note = prepared
            .headers
            .iter()
            .find(|(k, _)| k == "X-Note")
            .expect("X-Note header");
        assert_eq!(note.1, "line1\nline2");
        assert_eq!(
            String::from_utf8(prepared.body.unwrap()).unwrap(),
            "line1\nline2"
        );
    }

    #[test]
    fn prepare_warns_for_cyclic_variable_references() {
        let vars = BTreeMap::from([
            ("base".to_string(), "https://example.com".to_string()),
            ("a".to_string(), "{{b}}".to_string()),
            ("b".to_string(), "{{a}}".to_string()),
        ]);
        let req = RequestSpec::new(Method::Get, "{{base}}/{{a}}")
            .with_header("X-Cycle", "{{a}}");
        let (prepared, warnings) = prepare(&req, &vars).unwrap();
        assert!(
            warnings
                .iter()
                .any(|w| w == "URL 中的变量存在循环引用：a → b → a"),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|w| w == "Header `X-Cycle` 中的变量存在循环引用：a → b → a"),
            "{warnings:?}"
        );
        assert_eq!(prepared.url, "https://example.com/%7B%7Ba%7D%7D");
        assert_eq!(prepared.headers[0].1, "{{a}}");
    }

    #[test]
    fn default_request_prepares_with_dev_environment() {
        let (prepared, warnings) = prepare(&default_request(), &default_variables()).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(prepared.url, "https://api.apilogue.dev/v1/users");
        assert_eq!(prepared.method, Method::Post);
        assert!(prepared.headers.iter().any(|(k, v)| k == "X-Tenant-Id" && v == "acme-labs"));
        assert!(prepared.headers.iter().any(|(k, v)| k == "Content-Type" && v == "application/json"));
        let body = String::from_utf8(prepared.body.unwrap()).unwrap();
        assert!(body.contains("林知夏"));
        assert!(body.contains("\"notify\": true"));
    }

    #[test]
    fn human_size_formats_readably() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1.00 KB");
        assert_eq!(human_size(1270), "1.24 KB");
        assert_eq!(human_size(1024 * 1024), "1.00 MB");
    }

    #[test]
    fn methods_format_and_cycle() {
        assert_eq!(Method::Get.as_str(), "GET");
        assert_eq!(Method::from_name("post"), Some(Method::Post));
        assert_eq!(Method::from_name("TRACE"), None);
        assert_eq!(Method::Post.next(), Method::Put);
        assert_eq!(Method::Options.next(), Method::Get);
    }

    #[test]
    fn urlencoded_body_encodes_and_resolves_variables() {
        let mut spec = RequestSpec::new(Method::Post, "https://api.example.com/login");
        spec.body = Some(Body::UrlEncoded {
            fields: vec![
                FormField::text("name", "林 知夏"),
                FormField::text("token", "{{token}}"),
                FormField {
                    name: "missing".into(),
                    value: "{{nope}}".into(),
                    is_file: false,
                    enabled: true,
                },
                FormField {
                    name: "off".into(),
                    value: "x".into(),
                    is_file: false,
                    enabled: false,
                },
            ],
        });
        let vars = BTreeMap::from([("token".to_string(), "a&b".to_string())]);
        let (prepared, warnings) = prepare(&spec, &vars).unwrap();
        assert_eq!(
            String::from_utf8(prepared.body.unwrap()).unwrap(),
            "name=%E6%9E%97+%E7%9F%A5%E5%A4%8F&token=a%26b&missing=%7B%7Bnope%7D%7D"
        );
        assert!(prepared.headers.iter().any(|(k, v)| {
            k == "Content-Type" && v == "application/x-www-form-urlencoded"
        }));
        assert!(warnings.iter().any(|w| w.contains("nope")));
    }

    #[test]
    fn multipart_contains_text_and_file_parts_with_boundary() {
        let path = std::env::temp_dir().join(format!(
            "apilogue-multipart-{}.txt",
            std::process::id()
        ));
        std::fs::write(&path, b"hello file").unwrap();
        let mut spec = RequestSpec::new(Method::Post, "https://api.example.com/upload");
        spec.body = Some(Body::FormData {
            fields: vec![
                FormField::text("title", "Hello {{name}}"),
                FormField::file("avatar", path.to_string_lossy().to_string()),
                FormField::file("skipped", ""),
            ],
        });
        let vars = BTreeMap::from([("name".to_string(), "世界".to_string())]);
        let (prepared, warnings) = prepare(&spec, &vars).unwrap();
        let ctype = prepared
            .headers
            .iter()
            .find(|(k, _)| k == "Content-Type")
            .map(|(_, v)| v.clone())
            .unwrap();
        assert!(ctype.starts_with("multipart/form-data; boundary="));
        let boundary = ctype.split("boundary=").nth(1).unwrap().to_string();
        let body = String::from_utf8(prepared.body.unwrap()).unwrap();
        assert!(body.contains(&format!("--{boundary}\r\n")));
        assert!(body.contains("Content-Disposition: form-data; name=\"title\""));
        assert!(body.contains("Hello 世界"));
        assert!(body.contains("name=\"avatar\"; filename=\"apilogue-multipart-"));
        assert!(body.contains("Content-Type: text/plain; charset=utf-8"));
        assert!(body.contains("hello file"));
        assert!(body.ends_with(&format!("--{boundary}--\r\n")));
        assert!(warnings.iter().any(|w| w.contains("未选择文件")));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn binary_body_reads_file_and_reports_missing_paths() {
        let path = std::env::temp_dir().join(format!(
            "apilogue-binary-{}.png",
            std::process::id()
        ));
        std::fs::write(&path, [0x89, 0x50, 0x4e, 0x47]).unwrap();
        let mut spec = RequestSpec::new(Method::Put, "https://api.example.com/blob");
        spec.body = Some(Body::Binary {
            path: path.to_string_lossy().to_string(),
            content_type: String::new(),
        });
        let (prepared, _) = prepare(&spec, &BTreeMap::new()).unwrap();
        assert_eq!(prepared.body.unwrap(), vec![0x89, 0x50, 0x4e, 0x47]);
        assert!(prepared
            .headers
            .iter()
            .any(|(k, v)| k == "Content-Type" && v == "image/png"));
        let _ = std::fs::remove_file(&path);

        spec.body = Some(Body::Binary {
            path: "  ".into(),
            content_type: String::new(),
        });
        assert_eq!(
            prepare(&spec, &BTreeMap::new()).unwrap_err(),
            PrepareError::EmptyFile {
                field: "binary".into()
            }
        );
        spec.body = Some(Body::Binary {
            path: "definitely-missing-apilogue-file.bin".into(),
            content_type: String::new(),
        });
        assert!(matches!(
            prepare(&spec, &BTreeMap::new()).unwrap_err(),
            PrepareError::FileRead { .. }
        ));
    }

    #[test]
    fn large_body_file_warning_threshold_and_duplicate_headers_custom_content_type() {
        // REQ-25: files above the 25 MB threshold emit a readable warning.
        assert_eq!(LARGE_BODY_FILE_WARN_BYTES, 25 * 1024 * 1024);
        assert!(large_file_warning("文件字段 `upload`", "big.bin", LARGE_BODY_FILE_WARN_BYTES)
            .is_none());
        let warning = large_file_warning(
            "文件字段 `upload`",
            "big.bin",
            LARGE_BODY_FILE_WARN_BYTES + 1,
        )
        .unwrap();
        assert!(warning.contains("文件字段 `upload`"));
        assert!(warning.contains("big.bin"));
        assert!(warning.contains("较大"));
        assert!(warning.contains("25.00 MB"));

        // Duplicate headers are preserved and a custom Content-Type is never overwritten.
        let mut spec = RequestSpec::new(Method::Post, "https://api.example.com/upload");
        spec.headers = vec![
            KeyValue::new("X-Tag", "alpha"),
            KeyValue::new("X-Tag", "beta"),
            KeyValue::new("Content-Type", "multipart/form-data; boundary=custom-boundary"),
            KeyValue {
                name: "X-Tag".into(),
                value: "ignored".into(),
                enabled: false,
            },
        ];
        let path = std::env::temp_dir().join(format!(
            "apilogue-req25-multi-{}.txt",
            std::process::id()
        ));
        std::fs::write(&path, b"file-one").unwrap();
        let path_text = path.to_string_lossy().to_string();
        spec.body = Some(Body::FormData {
            fields: vec![
                FormField::text("title", "报告"),
                FormField::file("attachments", &path_text),
                FormField::file("attachments", &path_text),
            ],
        });
        let (prepared, warnings) = prepare(&spec, &BTreeMap::new()).unwrap();
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        let tags: Vec<&str> = prepared
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("X-Tag"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(tags, vec!["alpha", "beta"]);
        let content_types: Vec<&str> = prepared
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("Content-Type"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(
            content_types,
            vec!["multipart/form-data; boundary=custom-boundary"]
        );
        let multipart = String::from_utf8(prepared.body.unwrap()).unwrap();
        assert!(multipart.contains("name=\"title\""));
        assert_eq!(multipart.matches("name=\"attachments\"; filename=").count(), 2);
        assert_eq!(multipart.matches("file-one").count(), 2);

        // Urlencoded body also keeps a custom Content-Type.
        let mut form = RequestSpec::new(Method::Post, "https://api.example.com/login");
        form.headers = vec![KeyValue::new("Content-Type", "application/vnd.custom+form")];
        form.body = Some(Body::UrlEncoded {
            fields: vec![FormField::text("a", "1"), FormField::text("a", "2")],
        });
        let (prepared, _) = prepare(&form, &BTreeMap::new()).unwrap();
        assert_eq!(
            prepared.headers,
            vec![(
                "Content-Type".to_string(),
                "application/vnd.custom+form".to_string()
            )]
        );
        assert_eq!(
            String::from_utf8(prepared.body.unwrap()).unwrap(),
            "a=1&a=2"
        );

        // Binary body also keeps a custom Content-Type.
        let mut binary = RequestSpec::new(Method::Post, "https://api.example.com/blob");
        binary.headers = vec![KeyValue::new("Content-Type", "application/x-custom")];
        binary.body = Some(Body::Binary {
            path: path_text,
            content_type: "image/png".into(),
        });
        let (prepared, _) = prepare(&binary, &BTreeMap::new()).unwrap();
        assert_eq!(
            prepared.headers,
            vec![(
                "Content-Type".to_string(),
                "application/x-custom".to_string()
            )]
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn content_type_guess_covers_common_extensions() {
        assert_eq!(guess_content_type("a/b/data.json"), "application/json");
        assert_eq!(guess_content_type("C:\\tmp\\photo.JPG"), "image/jpeg");
        assert_eq!(guess_content_type("notes.txt"), "text/plain; charset=utf-8");
        assert_eq!(guess_content_type("noext"), "application/octet-stream");
    }

    #[test]
    fn streaming_prepare_builds_lazy_binary_and_multipart_bodies() {
        let path = std::env::temp_dir().join(format!(
            "apilogue-req26-stream-{}.bin",
            std::process::id()
        ));
        std::fs::write(&path, b"streamed-file-content-0123456789").unwrap();
        let path_text = path.to_string_lossy().to_string();

        // Streaming binary: body stays in memory-free lazy form.
        let mut binary = RequestSpec::new(Method::Post, "https://api.example.com/blob");
        binary.stream_files = true;
        binary.body = Some(Body::Binary {
            path: path_text.clone(),
            content_type: String::new(),
        });
        let (prepared, warnings) = prepare(&binary, &BTreeMap::new()).unwrap();
        assert!(warnings.is_empty(), "warnings={warnings:?}");
        assert!(prepared.body.is_none(), "streamed body must not be loaded");
        let stream = prepared.stream_body.clone().expect("stream body populated");
        assert_eq!(stream.total_len, 32);
        assert_eq!(
            stream.parts,
            vec![StreamPart::File {
                path: path_text.clone(),
                len: 32
            }]
        );
        let content_type = prepared
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone())
            .unwrap();
        assert_eq!(content_type, guess_content_type(&path_text));

        // Streaming multipart: text part bytes + lazy file part.
        let mut form = RequestSpec::new(Method::Post, "https://api.example.com/upload");
        form.stream_files = true;
        form.body = Some(Body::FormData {
            fields: vec![
                FormField::text("title", "报告"),
                FormField::file("attachments", &path_text),
                FormField::file("attachments", &path_text),
            ],
        });
        let (prepared, _) = prepare(&form, &BTreeMap::new()).unwrap();
        assert!(prepared.body.is_none());
        let stream = prepared.stream_body.expect("stream multipart");
        let content_type = prepared
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone())
            .unwrap();
        assert!(content_type.starts_with("multipart/form-data; boundary=----ApilogueFormBoundary"));
        let boundary = content_type
            .split("boundary=")
            .nth(1)
            .expect("boundary");
        let file_refs = stream
            .parts
            .iter()
            .filter(|p| matches!(p, StreamPart::File { .. }))
            .count();
        assert_eq!(file_refs, 2);
        // Reconstruct the streamed bytes and make sure it is valid multipart.
        let mut rendered = Vec::new();
        for part in &stream.parts {
            match part {
                StreamPart::Bytes(bytes) => rendered.extend_from_slice(bytes),
                StreamPart::File { path, .. } => {
                    rendered.extend_from_slice(&std::fs::read(path).unwrap())
                }
            }
        }
        assert_eq!(rendered.len() as u64, stream.total_len);
        let text = String::from_utf8(rendered).unwrap();
        assert!(text.starts_with(&format!("--{boundary}\r\n")), "text={text}");
        assert!(text.contains("name=\"title\""), "text={text}");
        assert_eq!(text.matches("name=\"attachments\"; filename=").count(), 2);
        assert_eq!(text.matches("streamed-file-content-0123456789").count(), 2);
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));

        // Missing file is still reported as FileRead in streaming mode.
        let mut missing = RequestSpec::new(Method::Post, "https://api.example.com/upload");
        missing.stream_files = true;
        missing.body = Some(Body::Binary {
            path: "Z:\\definitely-missing\\req26.bin".into(),
            content_type: String::new(),
        });
        let err = prepare(&missing, &BTreeMap::new()).unwrap_err();
        assert!(matches!(err, PrepareError::FileRead { .. }), "err={err:?}");

        let _ = std::fs::remove_file(&path);
    }
}
