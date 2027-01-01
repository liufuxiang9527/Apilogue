//! Core request/environment data model.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
}

impl Method {
    pub const ALL: [Method; 7] = [
        Method::Get,
        Method::Post,
        Method::Put,
        Method::Patch,
        Method::Delete,
        Method::Head,
        Method::Options,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Head => "HEAD",
            Method::Options => "OPTIONS",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let upper = name.trim().to_ascii_uppercase();
        Method::ALL.into_iter().find(|m| m.as_str() == upper)
    }

    /// Next method in the UI method selector cycle.
    pub fn next(self) -> Self {
        let idx = Method::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Method::ALL[(idx + 1) % Method::ALL.len()]
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyValue {
    pub name: String,
    pub value: String,
    pub enabled: bool,
}

impl KeyValue {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            enabled: true,
        }
    }
}

/// One form field for `multipart/form-data` or `x-www-form-urlencoded` bodies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormField {
    pub name: String,
    /// Text value, or a file path when `is_file` is true.
    pub value: String,
    pub is_file: bool,
    pub enabled: bool,
}

impl FormField {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            is_file: false,
            enabled: true,
        }
    }

    pub fn file(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: path.into(),
            is_file: true,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    Raw {
        content_type: String,
        content: String,
    },
    /// `multipart/form-data` with text and file parts (REQ-08).
    FormData {
        fields: Vec<FormField>,
    },
    /// `application/x-www-form-urlencoded` key/value fields (REQ-09).
    UrlEncoded {
        fields: Vec<FormField>,
    },
    /// Raw bytes of a single file (REQ-10).
    Binary {
        path: String,
        content_type: String,
    },
    /// GraphQL request built from a query document + variables JSON (REQ-11 /
    /// PRO-07). Prepared into a JSON body `{"query":…,"variables":…}`.
    GraphQL {
        query: String,
        variables: String,
    },
}

/// One piece of a streamed request body (REQ-26): either in-memory bytes or a
/// file path that is read lazily by the HTTP transport in chunks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamPart {
    Bytes(Vec<u8>),
    File { path: String, len: u64 },
}

/// REQ-26: a request body made of streamed parts (single binary file or a
/// multipart/form-data envelope with file parts) without loading files into
/// memory during [`prepare`](crate::prepare).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StreamBody {
    pub parts: Vec<StreamPart>,
    /// Total number of bytes across all parts (used for Content-Length and
    /// upload progress).
    pub total_len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestSpec {
    pub method: Method,
    /// May contain `{{variable}}` placeholders.
    pub url: String,
    pub headers: Vec<KeyValue>,
    pub body: Option<Body>,
    /// `None` → default 30 s.
    pub timeout_ms: Option<u64>,
    /// Whether 3xx redirects are followed (default `true`).
    pub follow_redirects: bool,
    /// Maximum redirect hops followed when `follow_redirects` is true (1–50).
    pub max_redirects: usize,
    /// Validate TLS certificates (default `true`; REQ-16).
    pub verify_tls: bool,
    /// Optional per-request HTTP proxy URL, e.g. `http://127.0.0.1:7890`.
    pub proxy: Option<String>,
    /// Comma-separated extra proxy bypass rules (SEC-02), appended to `NO_PROXY`.
    pub proxy_bypass: Option<String>,
    /// `"auto"` (default) / `"http1"` / `"http2"`.
    pub http_version: String,
    /// SEC-09: explicit opt-in that lets non-http(s) schemes (`file://`,
    /// `data://`, ...) pass [`prepare`] with a warning instead of being
    /// rejected (default `false`). The HTTP transport still only supports
    /// http / https.
    pub allow_dangerous_protocols: bool,
    /// REQ-26: stream binary / multipart file bodies from disk instead of
    /// loading the whole file into `PreparedRequest.body` (default `false`,
    /// keeping in-memory behavior for preview / snippet callers).
    pub stream_files: bool,
    /// REQ-13: optional AWS Signature Version 4 credentials applied by `prepare`.
    pub aws_sigv4: Option<crate::sigv4::AwsSigV4Config>,
    /// REQ-13: optional OAuth 1.0a HMAC-SHA1 credentials applied by `prepare`.
    pub oauth1: Option<crate::oauth1::OAuth1Config>,
    /// REQ-13: optional HTTP Digest credentials handled by the HTTP transport.
    pub digest_auth: Option<crate::digest::DigestCredentials>,
    /// REQ-13: optional NTLMv2 credentials handled by the HTTP transport.
    pub ntlm_auth: Option<crate::ntlm::NtlmCredentials>,
    /// REQ-13: optional Hawk authentication credentials applied by `prepare`.
    pub hawk_auth: Option<crate::hawk::HawkCredentials>,
}

impl RequestSpec {
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout_ms: None,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: None,
            proxy_bypass: None,
            http_version: "auto".to_string(),
            allow_dangerous_protocols: false,
            stream_files: false,
            aws_sigv4: None,
            oauth1: None,
            digest_auth: None,
            ntlm_auth: None,
            hawk_auth: None,
        }
    }

    pub fn with_follow_redirects(mut self, follow: bool) -> Self {
        self.follow_redirects = follow;
        self
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push(KeyValue::new(name, value));
        self
    }

    /// Disable matching header(s) (case-insensitive name).
    pub fn disabled_header(mut self, name: &str) -> Self {
        for h in &mut self.headers {
            if h.name.eq_ignore_ascii_case(name) {
                h.enabled = false;
            }
        }
        self
    }

    pub fn with_json_body(mut self, content: impl Into<String>) -> Self {
        self.body = Some(Body::Raw {
            content_type: "application/json".to_string(),
            content: content.into(),
        });
        self
    }

    pub fn with_timeout_ms(mut self, ms: u64) -> Self {
        self.timeout_ms = Some(ms);
        self
    }
}

/// MIME type guessed from a file extension (used for form-data file parts and
/// binary bodies). Falls back to `application/octet-stream`.
pub fn guess_content_type(path: &str) -> &'static str {
    let ext = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "json" => "application/json",
        "xml" => "application/xml",
        "txt" | "log" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript",
        "csv" => "text/csv; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// Human readable byte size, e.g. `1.24 KB`.
pub fn human_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.2} KB", b / KB)
    } else if b < KB * KB * KB {
        format!("{:.2} MB", b / (KB * KB))
    } else {
        format!("{:.2} GB", b / (KB * KB * KB))
    }
}
