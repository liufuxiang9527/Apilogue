//! cURL command import / export (REQ-18 / REQ-19).
//!
//! `parse_curl` accepts a pasted command line (POSIX shell, Windows `^` or
//! PowerShell backtick continuations) and extracts method, URL, headers, body,
//! Basic auth, redirect following and timeout. `export_curl` renders a
//! `CurlRequest` back into a copy-pasteable command with POSIX single quotes.

use crate::model::KeyValue;

/// A `-F name=value` / `-F name=@path` multipart field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurlFormField {
    pub name: String,
    /// Text value, or a file path when `is_file` is true.
    pub value: String,
    pub is_file: bool,
}

/// Normalized request extracted from / rendered into a cURL command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurlRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<KeyValue>,
    /// Raw `--data-raw` / `-d` body.
    pub body: Option<String>,
    /// `-F name=value` / `-F name=@path` multipart fields (form-data).
    pub form_fields: Vec<CurlFormField>,
    /// `--data-urlencode name=value` fields (x-www-form-urlencoded).
    pub urlencoded_fields: Vec<KeyValue>,
    /// `--data-binary @path` file upload path.
    pub binary_path: Option<String>,
    /// `-u user:pass` → Basic auth.
    pub basic_auth: Option<(String, String)>,
    /// curl only follows redirects when `-L` is present.
    pub follow_redirects: bool,
    pub timeout_ms: Option<u64>,
}

impl Default for CurlRequest {
    fn default() -> Self {
        Self {
            method: "GET".into(),
            url: String::new(),
            headers: Vec::new(),
            body: None,
            form_fields: Vec::new(),
            urlencoded_fields: Vec::new(),
            binary_path: None,
            basic_auth: None,
            follow_redirects: false,
            timeout_ms: None,
        }
    }
}

const LONG_VALUE_OPTIONS: &[&str] = &[
    "output",
    "proxy",
    "connect-timeout",
    "cacert",
    "capath",
    "cert",
    "key",
    "resolve",
    "interface",
    "limit-rate",
    "retry",
    "retry-delay",
    "retry-max-time",
    "write-out",
    "dump-header",
    "cookie-jar",
    "output-dir",
    "proxy-user",
    "ciphers",
    "oauth2-bearer",
    "aws-sigv4",
    "form",
    "form-string",
    "upload-file",
    "config",
    "trace",
    "trace-ascii",
    "stderr",
    "max-redirs",
    "continue-at",
    "range",
    "time-cond",
    "proxy-header",
    "variable",
    "expand-url",
    "expand-data",
    "expand-header",
];

const SHORT_VALUE_OPTIONS: &[char] = &[
    'o', 'x', 'w', 'D', 'c', 'U', 'F', 'T', 'K', 'E', 'r', 'y', 'Y', 'z', 'C', 'P', 'Q',
];

/// Parse a pasted cURL command into a normalized request description.
pub fn parse_curl(input: &str) -> Result<CurlRequest, String> {
    let normalized = normalize_continuations(input);
    let tokens = tokenize(&normalized)?;
    let Some(first) = tokens.first() else {
        return Err("cURL 命令为空".into());
    };
    let program = first
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(first)
        .to_ascii_lowercase();
    if program != "curl" && program != "curl.exe" {
        return Err(format!(
            "不是 cURL 命令：需要以 curl 开头（当前为 `{first}`）"
        ));
    }

    let mut method: Option<String> = None;
    let mut url: Option<String> = None;
    let mut headers: Vec<KeyValue> = Vec::new();
    let mut data_parts: Vec<String> = Vec::new();
    let mut form_fields: Vec<CurlFormField> = Vec::new();
    let mut urlencoded_fields: Vec<KeyValue> = Vec::new();
    let mut binary_path: Option<String> = None;
    let mut get_flag = false;
    let mut head_flag = false;
    let mut follow = false;
    let mut timeout_ms: Option<u64> = None;
    let mut basic_auth: Option<(String, String)> = None;

    let mut i = 1;
    while i < tokens.len() {
        let tok = tokens[i].clone();
        i += 1;

        if tok == "--" {
            if url.is_none() && i < tokens.len() {
                url = Some(tokens[i].clone());
            }
            break;
        }

        if let Some(rest) = tok.strip_prefix("--") {
            let (name, inline) = match rest.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (rest, None),
            };
            match name {
                "request" => {
                    let v = next_val(&tokens, &mut i, inline, "--request")?;
                    method = Some(v.trim().to_ascii_uppercase());
                }
                "header" => {
                    let v = next_val(&tokens, &mut i, inline, "--header")?;
                    push_header(&mut headers, &v);
                }
                "url" => {
                    url = Some(next_val(&tokens, &mut i, inline, "--url")?);
                }
                "data" | "data-raw" | "data-ascii" => {
                    let v = next_val(&tokens, &mut i, inline, name)?;
                    data_parts.push(v);
                }
                "data-binary" => {
                    let v = next_val(&tokens, &mut i, inline, name)?;
                    if let Some(path) = v.strip_prefix('@') {
                        binary_path = Some(path.to_string());
                    } else {
                        data_parts.push(v);
                    }
                }
                "data-urlencode" => {
                    let v = next_val(&tokens, &mut i, inline, name)?;
                    match v.split_once('=') {
                        Some((k, val)) if !k.is_empty() && !val.starts_with('@') => {
                            urlencoded_fields.push(KeyValue::new(k, val));
                        }
                        _ => data_parts.push(v),
                    }
                }
                "form" | "form-string" => {
                    let v = next_val(&tokens, &mut i, inline, name)?;
                    if let Some(field) = parse_form_field(&v) {
                        form_fields.push(field);
                    }
                }
                "json" => {
                    let v = next_val(&tokens, &mut i, inline, "--json")?;
                    push_header(&mut headers, "Content-Type: application/json");
                    push_header(&mut headers, "Accept: application/json");
                    data_parts.push(v);
                }
                "user" => {
                    let v = next_val(&tokens, &mut i, inline, "--user")?;
                    basic_auth = Some(split_basic(&v));
                }
                "user-agent" => {
                    let v = next_val(&tokens, &mut i, inline, "--user-agent")?;
                    push_header(&mut headers, &format!("User-Agent: {v}"));
                }
                "referer" => {
                    let v = next_val(&tokens, &mut i, inline, "--referer")?;
                    push_header(&mut headers, &format!("Referer: {v}"));
                }
                "cookie" => {
                    let v = next_val(&tokens, &mut i, inline, "--cookie")?;
                    push_header(&mut headers, &format!("Cookie: {v}"));
                }
                "max-time" => {
                    let v = next_val(&tokens, &mut i, inline, "--max-time")?;
                    timeout_ms = Some(parse_timeout(&v, "--max-time")?);
                }
                "location" | "location-trusted" => follow = true,
                "get" => get_flag = true,
                "head" => head_flag = true,
                _ if LONG_VALUE_OPTIONS.contains(&name) => {
                    let _ = next_val(&tokens, &mut i, inline, name)?;
                }
                _ => {
                    // Remaining long options are boolean switches (compressed,
                    // insecure, silent, http2, ...) or unknown flags: ignore.
                }
            }
            continue;
        }

        if tok.starts_with('-') && tok.len() >= 2 && tok != "-" {
            let body = &tok[1..];
            let first = body.chars().next().unwrap();
            let rest = &body[first.len_utf8()..];
            let inline = if rest.is_empty() { None } else { Some(rest) };
            match first {
                'X' => {
                    let v = next_val(&tokens, &mut i, inline, "-X")?;
                    method = Some(v.trim().to_ascii_uppercase());
                }
                'H' => {
                    let v = next_val(&tokens, &mut i, inline, "-H")?;
                    push_header(&mut headers, &v);
                }
                'd' => {
                    let v = next_val(&tokens, &mut i, inline, "-d")?;
                    data_parts.push(v);
                }
                'F' => {
                    let v = next_val(&tokens, &mut i, inline, "-F")?;
                    if let Some(field) = parse_form_field(&v) {
                        form_fields.push(field);
                    }
                }
                'u' => {
                    let v = next_val(&tokens, &mut i, inline, "-u")?;
                    basic_auth = Some(split_basic(&v));
                }
                'A' => {
                    let v = next_val(&tokens, &mut i, inline, "-A")?;
                    push_header(&mut headers, &format!("User-Agent: {v}"));
                }
                'e' => {
                    let v = next_val(&tokens, &mut i, inline, "-e")?;
                    push_header(&mut headers, &format!("Referer: {v}"));
                }
                'b' => {
                    let v = next_val(&tokens, &mut i, inline, "-b")?;
                    push_header(&mut headers, &format!("Cookie: {v}"));
                }
                'm' => {
                    let v = next_val(&tokens, &mut i, inline, "-m")?;
                    timeout_ms = Some(parse_timeout(&v, "-m")?);
                }
                c if SHORT_VALUE_OPTIONS.contains(&c) => {
                    let _ = next_val(&tokens, &mut i, inline, &format!("-{c}"))?;
                }
                _ => {
                    // Boolean flags (possibly clustered, e.g. `-sSL`).
                    for f in body.chars() {
                        match f {
                            'G' => get_flag = true,
                            'I' => head_flag = true,
                            'L' => follow = true,
                            _ => {}
                        }
                    }
                }
            }
            continue;
        }

        if url.is_none() {
            url = Some(tok);
        }
    }

    let mut url = url.ok_or_else(|| "cURL 命令缺少 URL".to_string())?;
    let mut body = if data_parts.is_empty() {
        None
    } else {
        Some(data_parts.join("&"))
    };

    if get_flag {
        if let Some(data) = body.take() {
            if data.is_empty() {
                // nothing to append
            } else if url.contains('?') {
                url.push('&');
                url.push_str(&data);
            } else {
                url.push('?');
                url.push_str(&data);
            }
        }
    }

    let structured_body = !form_fields.is_empty()
        || !urlencoded_fields.is_empty()
        || binary_path.is_some();
    let method = match method {
        Some(m) if !m.is_empty() => m,
        _ => {
            if head_flag {
                "HEAD".into()
            } else if get_flag {
                "GET".into()
            } else if body.is_some() || structured_body {
                "POST".into()
            } else {
                "GET".into()
            }
        }
    };

    Ok(CurlRequest {
        method,
        url,
        headers,
        body,
        form_fields,
        urlencoded_fields,
        binary_path,
        basic_auth,
        follow_redirects: follow,
        timeout_ms,
    })
}

/// Render a request as a copy-pasteable POSIX-shell cURL command.
pub fn export_curl(req: &CurlRequest) -> String {
    let method = req.method.trim().to_ascii_uppercase();
    let method = if method.is_empty() {
        "GET".to_string()
    } else {
        method
    };
    let has_structured = !req.form_fields.is_empty()
        || !req.urlencoded_fields.is_empty()
        || req.binary_path.is_some();
    let mut parts: Vec<String> = vec!["curl".into()];
    if method != "GET" || req.body.is_some() || has_structured {
        parts.push(format!("-X {}", shell_quote(&method)));
    }
    parts.push(shell_quote(req.url.trim()));
    if req.follow_redirects {
        parts.push("-L".into());
    }
    if let Some(ms) = req.timeout_ms {
        if ms > 0 {
            parts.push(format!("--max-time {}", format_seconds(ms)));
        }
    }
    if let Some((user, pass)) = &req.basic_auth {
        parts.push(format!("-u {}", shell_quote(&format!("{user}:{pass}"))));
    }
    for header in &req.headers {
        if !header.enabled || header.name.trim().is_empty() {
            continue;
        }
        parts.push(format!(
            "-H {}",
            shell_quote(&format!("{}: {}", header.name.trim(), header.value))
        ));
    }
    for field in &req.form_fields {
        let value = if field.is_file {
            format!("{}=@{}", field.name, field.value)
        } else {
            format!("{}={}", field.name, field.value)
        };
        parts.push(format!("-F {}", shell_quote(&value)));
    }
    for field in &req.urlencoded_fields {
        parts.push(format!(
            "--data-urlencode {}",
            shell_quote(&format!("{}={}", field.name, field.value))
        ));
    }
    if let Some(path) = &req.binary_path {
        parts.push(format!("--data-binary {}", shell_quote(&format!("@{path}"))));
    }
    if let Some(body) = &req.body {
        parts.push(format!("--data-raw {}", shell_quote(body)));
    }
    parts.join(" ")
}

/* ----------------------------- helpers ----------------------------- */

/// Join line continuations (`\` POSIX, `` ` `` PowerShell, `^` cmd) and strip a
/// leading shell prompt such as `$ ` or `PS> `.
fn normalize_continuations(input: &str) -> String {
    let mut s = input.trim();
    loop {
        let trimmed = s.trim_start();
        let mut stripped = false;
        for prefix in ["PS>", "PS ", "$ ", "> "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                s = rest;
                stripped = true;
                break;
            }
        }
        if !stripped {
            break;
        }
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' || c == '`' || c == '^' {
            let mut j = i + 1;
            while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '\n' || chars[j] == '\r') {
                if chars[j] == '\r' {
                    j += 1;
                    if j < chars.len() && chars[j] == '\n' {
                        j += 1;
                    }
                } else {
                    j += 1;
                }
                while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                    j += 1;
                }
                out.push(' ');
                i = j;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn tokenize(s: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_token = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(ch) => cur.push(ch),
                        None => return Err("cURL 命令中存在未闭合的单引号".into()),
                    }
                }
            }
            '"' => {
                in_token = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(esc @ ('"' | '\\' | '$' | '`')) => cur.push(esc),
                            Some(other) => {
                                cur.push('\\');
                                cur.push(other);
                            }
                            None => return Err("cURL 命令中存在未闭合的双引号".into()),
                        },
                        Some(ch) => cur.push(ch),
                        None => return Err("cURL 命令中存在未闭合的双引号".into()),
                    }
                }
            }
            '\\' => {
                in_token = true;
                match chars.next() {
                    Some(esc) => cur.push(esc),
                    None => cur.push('\\'),
                }
            }
            ch if ch.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut cur));
                    in_token = false;
                }
            }
            ch => {
                in_token = true;
                cur.push(ch);
            }
        }
    }
    if in_token {
        tokens.push(cur);
    }
    Ok(tokens)
}

fn next_val(
    tokens: &[String],
    i: &mut usize,
    inline: Option<&str>,
    flag: &str,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v.to_string());
    }
    if *i < tokens.len() {
        let v = tokens[*i].clone();
        *i += 1;
        Ok(v)
    } else {
        Err(format!("选项 {flag} 缺少参数"))
    }
}

fn push_header(headers: &mut Vec<KeyValue>, raw: &str) {
    let raw = raw.trim();
    if raw.is_empty() {
        return;
    }
    // curl: `-H 'Name:'` removes a header; `-H 'Name;'` sends an empty value.
    if let Some(rest) = raw.strip_suffix(':') {
        if !rest.contains(':') {
            return;
        }
    }
    let (name, value) = match raw.split_once(':') {
        Some((name, value)) => (name.trim(), value.trim()),
        None => match raw.strip_suffix(';') {
            Some(name) => (name.trim(), ""),
            None => return,
        },
    };
    if name.is_empty() {
        return;
    }
    headers.push(KeyValue::new(name.to_string(), value.to_string()));
}

fn split_basic(raw: &str) -> (String, String) {
    match raw.split_once(':') {
        Some((user, pass)) => (user.to_string(), pass.to_string()),
        None => (raw.to_string(), String::new()),
    }
}

fn parse_form_field(raw: &str) -> Option<CurlFormField> {
    let (name, value) = raw.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(path) = value
        .strip_prefix('@')
        .or_else(|| value.strip_prefix('<'))
    {
        let path = path.split_once(";type=").map(|(p, _)| p).unwrap_or(path);
        Some(CurlFormField {
            name: name.to_string(),
            value: path.to_string(),
            is_file: true,
        })
    } else {
        Some(CurlFormField {
            name: name.to_string(),
            value: value.to_string(),
            is_file: false,
        })
    }
}

fn parse_timeout(raw: &str, flag: &str) -> Result<u64, String> {
    let secs: f64 = raw
        .trim()
        .parse()
        .map_err(|_| format!("{flag} 的取值不是有效秒数：{raw}"))?;
    if !secs.is_finite() || secs <= 0.0 {
        return Err(format!("{flag} 必须大于 0：{raw}"));
    }
    Ok(((secs * 1000.0).round() as u64).max(1))
}

fn format_seconds(ms: u64) -> String {
    let whole = ms / 1000;
    let frac = ms % 1000;
    if frac == 0 {
        whole.to_string()
    } else {
        let digits = format!("{frac:03}");
        let trimmed = digits.trim_end_matches('0');
        format!("{whole}.{trimmed}")
    }
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_get_with_headers() {
        let parsed = parse_curl(
            "curl 'https://api.example.com/v1/users?page=2' -H 'Accept: application/json' -H 'X-Tenant: acme'",
        )
        .unwrap();
        assert_eq!(parsed.method, "GET");
        assert_eq!(parsed.url, "https://api.example.com/v1/users?page=2");
        assert_eq!(
            parsed.headers,
            vec![
                KeyValue::new("Accept", "application/json"),
                KeyValue::new("X-Tenant", "acme"),
            ]
        );
        assert_eq!(parsed.body, None);
        assert!(!parsed.follow_redirects);
        assert_eq!(parsed.timeout_ms, None);
    }

    #[test]
    fn parses_post_json_with_single_quoted_body() {
        let cmd = r#"curl -X POST 'https://api.example.com/v1/users' -H 'Content-Type: application/json' --data-raw '{"name":"林知夏","role":"admin"}'"#;
        let parsed = parse_curl(cmd).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.url, "https://api.example.com/v1/users");
        assert_eq!(
            parsed.body.as_deref(),
            Some(r#"{"name":"林知夏","role":"admin"}"#)
        );
        assert_eq!(parsed.headers[0], KeyValue::new("Content-Type", "application/json"));
    }

    #[test]
    fn infers_post_put_and_get_from_data_and_flags() {
        let post = parse_curl("curl example.com/api -d 'a=1' -d 'b=2'").unwrap();
        assert_eq!(post.method, "POST");
        assert_eq!(post.body.as_deref(), Some("a=1&b=2"));

        let put = parse_curl("curl -XPUT https://example.com/items/1 -d '{\"x\":1}'").unwrap();
        assert_eq!(put.method, "PUT");

        let get = parse_curl("curl -G https://example.com/search -d 'q=rust' -d 'page=2'").unwrap();
        assert_eq!(get.method, "GET");
        assert_eq!(get.url, "https://example.com/search?q=rust&page=2");
        assert_eq!(get.body, None);
    }

    #[test]
    fn parses_basic_auth_redirects_timeout_and_url_option() {
        let parsed = parse_curl(
            "curl -sSL --max-time 2.5 -u alice:s3cret --url https://example.com/me",
        )
        .unwrap();
        assert!(parsed.follow_redirects);
        assert_eq!(parsed.timeout_ms, Some(2500));
        assert_eq!(
            parsed.basic_auth,
            Some(("alice".to_string(), "s3cret".to_string()))
        );
        assert_eq!(parsed.url, "https://example.com/me");
        assert_eq!(parsed.method, "GET");

        let no_colon = parse_curl("curl -u token-only https://example.com").unwrap();
        assert_eq!(no_colon.basic_auth, Some(("token-only".to_string(), String::new())));
    }

    #[test]
    fn supports_line_continuations_and_prompts() {
        let posix = "curl -X POST https://example.com/api \\\n  -H 'Accept: application/json' \\\n  -d '{\"a\":1}'";
        let parsed = parse_curl(posix).unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.headers.len(), 1);
        assert_eq!(parsed.body.as_deref(), Some("{\"a\":1}"));

        let powershell = "PS> curl.exe -X DELETE `\n  'https://example.com/items/1' `\n  -H 'X-Trace: abc'";
        let parsed = parse_curl(powershell).unwrap();
        assert_eq!(parsed.method, "DELETE");
        assert_eq!(parsed.url, "https://example.com/items/1");
        assert_eq!(parsed.headers, vec![KeyValue::new("X-Trace", "abc")]);

        let cmd = "$ curl https://example.com/ping ^\n  -H 'Accept: */*'";
        assert_eq!(parse_curl(cmd).unwrap().headers.len(), 1);
    }

    #[test]
    fn handles_header_variants_and_ignored_flags() {
        let parsed = parse_curl(
            "curl -k --compressed -H 'X-Empty;' -H 'X-Removed:' -o out.json -H 'Cookie: a=1' https://example.com",
        )
        .unwrap();
        assert_eq!(
            parsed.headers,
            vec![
                KeyValue::new("X-Empty", ""),
                KeyValue::new("Cookie", "a=1"),
            ]
        );
        assert_eq!(parsed.url, "https://example.com");
    }

    #[test]
    fn reports_clear_errors() {
        assert!(parse_curl("").is_err());
        assert!(parse_curl("wget https://example.com").unwrap_err().contains("不是 cURL"));
        assert!(parse_curl("curl -H 'Accept: x'").unwrap_err().contains("缺少 URL"));
        assert!(parse_curl("curl -X").unwrap_err().contains("-X"));
        assert!(parse_curl("curl 'https://example.com").unwrap_err().contains("单引号"));
        assert!(parse_curl("curl --max-time 0 https://example.com").is_err());
    }

    #[test]
    fn export_then_parse_roundtrips_complex_request() {
        let original = CurlRequest {
            method: "PATCH".into(),
            url: "https://api.example.com/v1/users/42?dry_run=true".into(),
            headers: vec![
                KeyValue::new("Accept", "application/json"),
                KeyValue::new("X-Note", "it's fine"),
            ],
            body: Some("{\n  \"name\": \"O'Brien\",\n  \"tags\": [\"a\", \"b\"]\n}".into()),
            form_fields: Vec::new(),
            urlencoded_fields: Vec::new(),
            binary_path: None,
            basic_auth: Some(("alice".into(), "p@ss:word".into())),
            follow_redirects: true,
            timeout_ms: Some(1500),
        };
        let cmd = export_curl(&original);
        assert!(cmd.starts_with("curl -X 'PATCH' 'https://api.example.com/v1/users/42?dry_run=true'"));
        assert!(cmd.contains("-L"));
        assert!(cmd.contains("--max-time 1.5"));
        assert!(cmd.contains("-u 'alice:p@ss:word'"));
        assert!(cmd.contains("--data-raw"));
        let parsed = parse_curl(&cmd).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn export_get_omits_method_unless_body_present() {
        let mut req = CurlRequest {
            url: "https://example.com/items".into(),
            ..Default::default()
        };
        let cmd = export_curl(&req);
        assert_eq!(cmd, "curl 'https://example.com/items'");

        req.body = Some("raw".into());
        let cmd = export_curl(&req);
        assert!(cmd.starts_with("curl -X 'GET' 'https://example.com/items'"));
        let parsed = parse_curl(&cmd).unwrap();
        assert_eq!(parsed.method, "GET");
        assert_eq!(parsed.body.as_deref(), Some("raw"));
    }

    #[test]
    fn parses_form_urlencoded_and_binary_body_options() {
        let form = parse_curl(
            "curl -F 'title=hello' -F 'avatar=@C:\\tmp\\a.png;type=image/png' https://example.com/upload",
        )
        .unwrap();
        assert_eq!(form.method, "POST");
        assert_eq!(form.form_fields.len(), 2);
        assert_eq!(
            form.form_fields[0],
            CurlFormField {
                name: "title".into(),
                value: "hello".into(),
                is_file: false
            }
        );
        assert_eq!(
            form.form_fields[1],
            CurlFormField {
                name: "avatar".into(),
                value: "C:\\tmp\\a.png".into(),
                is_file: true
            }
        );

        let encoded = parse_curl(
            "curl --data-urlencode 'name=林 知夏' --data-urlencode 'filter=a=b&c' https://example.com/search",
        )
        .unwrap();
        assert_eq!(encoded.method, "POST");
        assert!(encoded.body.is_none());
        assert_eq!(
            encoded.urlencoded_fields,
            vec![
                KeyValue::new("name", "林 知夏"),
                KeyValue::new("filter", "a=b&c"),
            ]
        );

        let binary = parse_curl(
            "curl -X PUT --data-binary '@/data/file.bin' https://example.com/blob",
        )
        .unwrap();
        assert_eq!(binary.method, "PUT");
        assert_eq!(binary.binary_path.as_deref(), Some("/data/file.bin"));
        assert!(binary.body.is_none());
    }

    #[test]
    fn export_roundtrips_structured_body_kinds() {
        let form = CurlRequest {
            method: "POST".into(),
            url: "https://example.com/upload".into(),
            form_fields: vec![
                CurlFormField {
                    name: "title".into(),
                    value: "hello 'world'".into(),
                    is_file: false,
                },
                CurlFormField {
                    name: "avatar".into(),
                    value: "C:\\tmp\\a.png".into(),
                    is_file: true,
                },
            ],
            ..Default::default()
        };
        let cmd = export_curl(&form);
        assert!(cmd.contains("-F 'title=hello '\\''world'\\'''"));
        assert!(cmd.contains("-F 'avatar=@C:\\tmp\\a.png'"));
        assert_eq!(parse_curl(&cmd).unwrap(), form);

        let encoded = CurlRequest {
            method: "POST".into(),
            url: "https://example.com/search".into(),
            urlencoded_fields: vec![
                KeyValue::new("name", "林 知夏"),
                KeyValue::new("token", "a&b"),
            ],
            ..Default::default()
        };
        assert_eq!(parse_curl(&export_curl(&encoded)).unwrap(), encoded);

        let binary = CurlRequest {
            method: "PUT".into(),
            url: "https://example.com/blob".into(),
            binary_path: Some("/data/file.bin".into()),
            ..Default::default()
        };
        let cmd = export_curl(&binary);
        assert!(cmd.contains("--data-binary '@/data/file.bin'"));
        assert_eq!(parse_curl(&cmd).unwrap(), binary);
    }

    #[test]
    fn double_quoted_escapes_and_json_option() {
        let parsed =
            parse_curl("curl --json \"{\\\"a\\\":\\\"b\\\"}\" https://example.com/api").unwrap();
        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.body.as_deref(), Some(r#"{"a":"b"}"#));
        assert!(parsed
            .headers
            .contains(&KeyValue::new("Content-Type", "application/json")));
    }
}
