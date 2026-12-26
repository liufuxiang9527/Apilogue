//! Apilogue core domain: request model, variable templating and request preparation.
//!
//! This crate is UI-free and has no network dependency so it can be reused by the
//! desktop app, CLI runner and tests.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

mod curl;
mod model;
mod query;
mod template;

pub use curl::{export_curl, parse_curl, CurlRequest};
pub use model::{human_size, Body, KeyValue, Method, RequestSpec};
pub use query::{build_url_with_query, parse_query, split_url};
pub use template::{resolve_template, TemplateResult};

/* ----------------------------- prepared request ----------------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    pub timeout: Duration,
    pub follow_redirects: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrepareError {
    EmptyUrl,
    InvalidUrl { url: String, reason: String },
    UnsupportedScheme { scheme: String },
    InvalidHeader { name: String },
    InvalidTimeout,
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
                "不支持的协议 `{scheme}`：仅允许 http / https（安全策略禁止 file:// 等协议）"
            ),
            PrepareError::InvalidHeader { name } => {
                write!(f, "Header 名称非法：`{name}`")
            }
            PrepareError::InvalidTimeout => write!(f, "超时时间必须大于 0"),
        }
    }
}

impl std::error::Error for PrepareError {}

const DEFAULT_TIMEOUT_MS: u64 = 30_000;

/// Resolve `{{variables}}` and validate a request, returning the concrete request
/// plus warnings for undefined variables (which are kept verbatim, per ENV-12).
pub fn prepare(
    request: &RequestSpec,
    vars: &BTreeMap<String, String>,
) -> Result<(PreparedRequest, Vec<String>), PrepareError> {
    let mut warnings: Vec<String> = Vec::new();

    let url_tpl = request.url.trim();
    let resolved = resolve_template(url_tpl, vars);
    warnings.extend(resolved.missing.iter().map(|v| format!("URL 中的变量 `{v}` 未定义")));
    if resolved.text.trim().is_empty() {
        return Err(PrepareError::EmptyUrl);
    }
    let parsed = url::Url::parse(resolved.text.trim()).map_err(|e| PrepareError::InvalidUrl {
        url: resolved.text.clone(),
        reason: e.to_string(),
    })?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(PrepareError::UnsupportedScheme {
                scheme: other.to_string(),
            })
        }
    }
    if parsed.host_str().is_none() {
        return Err(PrepareError::InvalidUrl {
            url: resolved.text.clone(),
            reason: "缺少主机名".into(),
        });
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for kv in &request.headers {
        if !kv.enabled {
            continue;
        }
        let name_res = resolve_template(kv.name.trim(), vars);
        warnings.extend(name_res.missing.iter().map(|v| format!("Header 名中的变量 `{v}` 未定义")));
        let name = name_res.text.trim().to_string();
        if name.is_empty() {
            continue;
        }
        if !is_valid_header_name(&name) {
            return Err(PrepareError::InvalidHeader { name });
        }
        let value_res = resolve_template(&kv.value, vars);
        warnings.extend(
            value_res
                .missing
                .iter()
                .map(|v| format!("Header `{name}` 中的变量 `{v}` 未定义")),
        );
        headers.push((name, value_res.text));
    }

    let body = match &request.body {
        None => None,
        Some(Body::Raw { content_type, content }) => {
            let resolved_body = resolve_template(content, vars);
            warnings.extend(
                resolved_body
                    .missing
                    .iter()
                    .map(|v| format!("请求体中的变量 `{v}` 未定义")),
            );
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-type")) {
                headers.push(("Content-Type".to_string(), content_type.clone()));
            }
            Some(resolved_body.text.into_bytes())
        }
    };

    let timeout_ms = request.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    if timeout_ms == 0 {
        return Err(PrepareError::InvalidTimeout);
    }

    Ok((
        PreparedRequest {
            method: request.method,
            url: parsed.to_string(),
            headers,
            body,
            timeout: Duration::from_millis(timeout_ms),
            follow_redirects: request.follow_redirects,
        },
        warnings,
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
}
