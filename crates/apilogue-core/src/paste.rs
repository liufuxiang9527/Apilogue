//! Smart paste detection (IO-17): recognize a cURL command, a raw HTTP
//! request message or a complete http/https URL and normalize it into the
//! request pieces the UI can fill in.

use crate::curl::{parse_curl, CurlFormField};
use crate::model::{KeyValue, Method};

/// Where a pasted request payload came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteSource {
    Curl,
    HttpMessage,
    Url,
}

impl PasteSource {
    pub fn id(self) -> &'static str {
        match self {
            PasteSource::Curl => "curl",
            PasteSource::HttpMessage => "http",
            PasteSource::Url => "url",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PasteSource::Curl => "cURL 命令",
            PasteSource::HttpMessage => "HTTP 报文",
            PasteSource::Url => "完整 URL",
        }
    }
}

/// Request body carried by a pasted request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastedBody {
    None,
    Raw(String),
    Form(Vec<CurlFormField>),
    UrlEncoded(Vec<KeyValue>),
    Binary(String),
}

/// Normalized request produced by [`detect_pasted_request`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastedRequest {
    pub source: PasteSource,
    pub method: String,
    pub url: String,
    /// Enabled headers only, in original order.
    pub headers: Vec<KeyValue>,
    pub body: PastedBody,
    /// `-u user:pass` from a cURL command.
    pub basic_auth: Option<(String, String)>,
    pub follow_redirects: bool,
    pub timeout_ms: Option<u64>,
}

/// True when `input` begins with a `curl` / `curl.exe` invocation (leading
/// shell or PowerShell prompts are ignored).
pub fn looks_like_curl_command(input: &str) -> bool {
    let mut text = input;
    loop {
        let trimmed = text.trim_start();
        let mut stripped = false;
        for prefix in ["PS>", "PS ", "$ ", "> "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                text = rest;
                stripped = true;
                break;
            }
        }
        if !stripped {
            text = trimmed;
            break;
        }
    }
    let first = text.split_whitespace().next().unwrap_or("");
    if first.contains("://") {
        return false;
    }
    let program = first
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(first)
        .to_ascii_lowercase();
    program == "curl" || program == "curl.exe"
}

/// True when the first line looks like an HTTP request line
/// (`METHOD target HTTP/x.y`).
pub fn looks_like_http_message(input: &str) -> bool {
    let first = input.lines().next().unwrap_or("").trim();
    let parts: Vec<&str> = first.split_whitespace().collect();
    parts.len() >= 3 && parts[2].to_ascii_uppercase().starts_with("HTTP/")
}

fn looks_like_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Recognize a pasted cURL command, raw HTTP request message or complete URL.
///
/// Returns a readable Chinese error when the text is empty or can't be
/// recognized. Unsupported/partial cURL options fall back to `parse_curl`
/// specific errors.
pub fn detect_pasted_request(input: &str) -> Result<PastedRequest, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("粘贴内容为空".into());
    }
    if looks_like_curl_command(trimmed) {
        let parsed = parse_curl(trimmed)?;
        return Ok(pasted_from_curl(parsed));
    }
    if looks_like_http_message(trimmed) {
        return parse_http_message(trimmed);
    }
    if looks_like_url(trimmed) {
        return parse_pasted_url(trimmed);
    }
    Err("无法识别粘贴内容：支持 cURL 命令、HTTP 报文或 http/https 完整 URL".into())
}

fn pasted_from_curl(req: crate::curl::CurlRequest) -> PastedRequest {
    let headers: Vec<KeyValue> = req.headers.into_iter().filter(|h| h.enabled).collect();
    let body = if !req.form_fields.is_empty() {
        PastedBody::Form(req.form_fields)
    } else if !req.urlencoded_fields.is_empty() {
        PastedBody::UrlEncoded(
            req.urlencoded_fields
                .into_iter()
                .filter(|f| f.enabled)
                .collect(),
        )
    } else if let Some(path) = req.binary_path {
        PastedBody::Binary(path)
    } else {
        match req.body {
            Some(text) if !text.is_empty() => PastedBody::Raw(text),
            _ => PastedBody::None,
        }
    };
    PastedRequest {
        source: PasteSource::Curl,
        method: req.method,
        url: req.url,
        headers,
        body,
        basic_auth: req.basic_auth,
        follow_redirects: req.follow_redirects,
        timeout_ms: req.timeout_ms,
    }
}

fn parse_pasted_url(text: &str) -> Result<PastedRequest, String> {
    if text.lines().count() > 1 || text.chars().any(|c| c.is_whitespace()) {
        return Err("URL 不能包含空白或换行".into());
    }
    let parsed = url::Url::parse(text).map_err(|err| format!("URL 格式无效：{err}"))?;
    let has_host = parsed.host_str().map(|h| !h.is_empty()).unwrap_or(false);
    if !has_host {
        return Err("URL 缺少主机名".into());
    }
    Ok(PastedRequest {
        source: PasteSource::Url,
        method: Method::Get.as_str().into(),
        url: text.to_string(),
        headers: Vec::new(),
        body: PastedBody::None,
        basic_auth: None,
        follow_redirects: true,
        timeout_ms: None,
    })
}

fn parse_http_message(input: &str) -> Result<PastedRequest, String> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let text = normalized.trim_start_matches('\n');
    let (head, raw_body) = match text.split_once("\n\n") {
        Some((head, body)) => (head, body),
        None => (text, ""),
    };
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("").trim();
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 3 {
        return Err("HTTP 请求行格式无效：应为「METHOD 路径 HTTP/1.1」".into());
    }
    let method = Method::from_name(parts[0])
        .ok_or_else(|| format!("不支持的 HTTP 方法：{}", parts[0]))?;
    let target = parts[1];
    let version = parts[2].to_ascii_uppercase();
    if !version.starts_with("HTTP/") {
        return Err(format!("HTTP 版本无效：{}", parts[2]));
    }

    let mut host: Option<String> = None;
    let mut headers: Vec<KeyValue> = Vec::new();
    for raw_line in lines {
        let line = raw_line.trim_end();
        if line.trim().is_empty() {
            continue;
        }
        // Obsolete header folding: continuation lines append to the previous value.
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = headers.last_mut() {
                last.value.push(' ');
                last.value.push_str(line.trim());
            }
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(format!("HTTP 报文头部格式无效：{line}"));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(format!("HTTP 报文头部缺少名称：{line}"));
        }
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("host") {
            if host.is_none() {
                host = Some(value);
            }
            continue;
        }
        // Content-Length is recalculated by the HTTP client from the body.
        if name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        headers.push(KeyValue::new(name.to_string(), value));
    }

    let url = if looks_like_url(target) {
        target.to_string()
    } else {
        let Some(host) = host else {
            return Err("HTTP 报文缺少 Host 头，无法确定请求地址".into());
        };
        if host.is_empty() {
            return Err("HTTP 报文的 Host 头为空".into());
        }
        let scheme = if host.ends_with(":443") { "https" } else { "http" };
        let path = if target == "*" {
            "/".to_string()
        } else if target.starts_with('/') {
            target.to_string()
        } else {
            format!("/{target}")
        };
        format!("{scheme}://{host}{path}")
    };

    let body = raw_body.trim_end_matches('\n');
    let body = if body.trim().is_empty() {
        PastedBody::None
    } else {
        PastedBody::Raw(body.to_string())
    };

    Ok(PastedRequest {
        source: PasteSource::HttpMessage,
        method: method.as_str().to_string(),
        url,
        headers,
        body,
        basic_auth: None,
        follow_redirects: true,
        timeout_ms: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_curl_is_recognized_into_fields() {
        let script = "$ curl -X POST 'https://api.example.com/v1/users?role=admin' \\\n  -H 'X-Tenant: acme' -H 'Content-Type: application/json' \\\n  -u alice:secret --max-time 12 --data-raw '{\"name\":\"Ada\"}'";
        let parsed = detect_pasted_request(script).unwrap();
        assert_eq!(parsed.source, PasteSource::Curl);
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "https://api.example.com/v1/users?role=admin");
        assert_eq!(parsed.headers.len(), 2);
        assert_eq!(parsed.headers[0].name, "X-Tenant");
        assert_eq!(parsed.headers[0].value, "acme");
        assert_eq!(parsed.body, PastedBody::Raw("{\"name\":\"Ada\"}".into()));
        assert_eq!(parsed.basic_auth, Some(("alice".into(), "secret".into())));
        assert_eq!(parsed.timeout_ms, Some(12_000));
        assert!(!parsed.follow_redirects);

        let form = detect_pasted_request("curl https://api.example.com/upload -F name=file -F avatar=@a.png -L")
            .unwrap();
        assert!(matches!(form.body, PastedBody::Form(_)));
        assert!(form.follow_redirects);
        if let PastedBody::Form(fields) = form.body {
            assert_eq!(fields.len(), 2);
            assert!(!fields[0].is_file);
            assert!(fields[1].is_file);
            assert_eq!(fields[1].value, "a.png");
        }

        let encoded = detect_pasted_request("curl https://api.example.com/token --data-urlencode grant_type=password --data-urlencode username=ada")
            .unwrap();
        assert!(matches!(encoded.body, PastedBody::UrlEncoded(_)));

        let binary = detect_pasted_request("curl -X PUT https://api.example.com/blob --data-binary @payload.bin")
            .unwrap();
        assert_eq!(binary.body, PastedBody::Binary("payload.bin".into()));
    }

    #[test]
    fn pasted_http_message_is_parsed_with_headers_and_body() {
        let message = "POST /v1/users?draft=1 HTTP/1.1\r\nHost: api.example.com:8080\r\nContent-Type: application/json\r\nContent-Length: 17\r\nX-Trace:  t-1  \r\n\r\n{\"name\":\"Ada\"}\r\n";
        let parsed = detect_pasted_request(message).unwrap();
        assert_eq!(parsed.source, PasteSource::HttpMessage);
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "http://api.example.com:8080/v1/users?draft=1");
        assert_eq!(parsed.headers.len(), 2);
        assert_eq!(parsed.headers[0].name, "Content-Type");
        assert_eq!(parsed.headers[1].value, "t-1");
        assert_eq!(parsed.body, PastedBody::Raw("{\"name\":\"Ada\"}".into()));
        assert!(parsed.follow_redirects);

        let absolute = detect_pasted_request(
            "GET https://api.example.com/items HTTP/1.1\nHost: ignored.example.com\nAccept: application/json",
        )
        .unwrap();
        assert_eq!(absolute.url, "https://api.example.com/items");
        assert_eq!(absolute.body, PastedBody::None);
        assert_eq!(absolute.headers.len(), 1);

        let secure = detect_pasted_request("GET /health HTTP/1.1\nHost: api.example.com:443")
            .unwrap();
        assert_eq!(secure.url, "https://api.example.com:443/health");

        let err = detect_pasted_request("GET /health HTTP/1.1\nAccept: */*").unwrap_err();
        assert!(err.contains("Host"), "{err}");
    }

    #[test]
    fn pasted_url_and_invalid_input_are_handled() {
        let url = detect_pasted_request("  https://api.example.com/v1/users?limit=10  ").unwrap();
        assert_eq!(url.source, PasteSource::Url);
        assert_eq!(url.method, "GET");
        assert_eq!(url.url, "https://api.example.com/v1/users?limit=10");
        assert_eq!(url.body, PastedBody::None);
        assert!(url.headers.is_empty());

        let empty = detect_pasted_request("   \n\t ").unwrap_err();
        assert!(empty.contains("为空"), "{empty}");
        let unknown = detect_pasted_request("hello world").unwrap_err();
        assert!(unknown.contains("无法识别"), "{unknown}");
        let bad_url = detect_pasted_request("https://api.example.com/a b").unwrap_err();
        assert!(!bad_url.is_empty());
        assert!(looks_like_curl_command("curl.exe https://x.test"));
        assert!(looks_like_http_message("DELETE /x HTTP/2"));
        assert!(!looks_like_curl_command("https://x.test/curl"));
    }
}
