//! OAuth 2.0 token cache helpers (SEC-06): build token-endpoint requests for
//! the client-credentials / refresh-token grants and parse token responses.

use serde_json::Value;

/// Refresh the cached access token when it is missing or within 30 seconds of
/// expiring. `expires_at_ms == 0` means "unknown / no expiry" and is only
/// refreshed when the access token itself is empty.
pub fn oauth_token_needs_refresh(access_token: &str, expires_at_ms: u64, now_ms: u64) -> bool {
    if access_token.trim().is_empty() {
        return true;
    }
    expires_at_ms > 0 && now_ms.saturating_add(30_000) >= expires_at_ms
}

/// Prepared form-encoded token request for an OAuth 2.0 token endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthTokenRequest {
    pub url: String,
    /// `client_credentials` or `refresh_token`.
    pub grant_type: String,
    /// Form fields sent as `application/x-www-form-urlencoded`.
    pub form: Vec<(String, String)>,
    /// Encoded request body (`key=value&...`).
    pub body: String,
}

/// Parsed OAuth 2.0 token response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthTokenData {
    pub access_token: String,
    /// New refresh token returned by the server (absent = keep old one).
    pub refresh_token: Option<String>,
    /// Absolute expiry in Unix milliseconds (`None` when `expires_in` absent).
    pub expires_at_ms: Option<u64>,
    pub token_type: String,
}

/// Build the token request (SEC-06). Uses `refresh_token` grant when the
/// access token is missing/expired and a refresh token is available, otherwise
/// falls back to `client_credentials`.
#[allow(clippy::too_many_arguments)]
pub fn build_oauth_token_request(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    scope: &str,
    refresh_token: &str,
    access_token: &str,
    expires_at_ms: u64,
    now_ms: u64,
) -> Result<OAuthTokenRequest, String> {
    let url = token_url.trim();
    if url.is_empty() {
        return Err("OAuth2 Token 端点 URL 不能为空".into());
    }
    let parsed = url::Url::parse(url).map_err(|err| format!("OAuth2 Token 端点 URL 无效：{err}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "OAuth2 Token 端点仅支持 http / https，不支持 `{}`",
            parsed.scheme()
        ));
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err("OAuth2 Token 端点 URL 缺少主机名".into());
    }
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("OAuth2 客户端 ID 不能为空".into());
    }
    let refresh_token = refresh_token.trim();
    let use_refresh = !refresh_token.is_empty()
        && (access_token.trim().is_empty()
            || oauth_token_needs_refresh(access_token, expires_at_ms, now_ms));
    let mut form: Vec<(String, String)> = Vec::new();
    if use_refresh {
        form.push(("grant_type".into(), "refresh_token".into()));
        form.push(("refresh_token".into(), refresh_token.to_string()));
        form.push(("client_id".into(), client_id.to_string()));
    } else {
        form.push(("grant_type".into(), "client_credentials".into()));
        form.push(("client_id".into(), client_id.to_string()));
    }
    let client_secret = client_secret.trim();
    if !client_secret.is_empty() {
        form.push(("client_secret".into(), client_secret.to_string()));
    }
    let scope = scope.trim();
    if !scope.is_empty() {
        form.push(("scope".into(), scope.to_string()));
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in &form {
        serializer.append_pair(key, value);
    }
    let body = serializer.finish();
    Ok(OAuthTokenRequest {
        url: url.to_string(),
        grant_type: if use_refresh {
            "refresh_token".into()
        } else {
            "client_credentials".into()
        },
        form,
        body,
    })
}

fn snippet(text: &str) -> String {
    let trimmed = text.trim();
    let mut out: String = trimmed.chars().take(200).collect();
    if trimmed.chars().count() > 200 {
        out.push('…');
    }
    out
}

/// Parse a token endpoint HTTP response into cached token data (SEC-06).
pub fn parse_oauth_token_response(
    status: u16,
    body: &str,
    now_ms: u64,
) -> Result<OAuthTokenData, String> {
    let json: Option<Value> = if body.trim().is_empty() {
        None
    } else {
        serde_json::from_str::<Value>(body).ok()
    };
    if !(200..300).contains(&status) {
        if let Some(Value::Object(map)) = &json {
            let error = map.get("error").and_then(|v| v.as_str()).unwrap_or("");
            let desc = map
                .get("error_description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !error.is_empty() || !desc.is_empty() {
                let detail = match (error.is_empty(), desc.is_empty()) {
                    (false, false) => format!("{error}（{desc}）"),
                    (false, true) => error.to_string(),
                    (true, false) => desc.to_string(),
                    (true, true) => String::new(),
                };
                return Err(format!("OAuth2 Token 端点返回 HTTP {status}：{detail}"));
            }
        }
        return Err(format!(
            "OAuth2 Token 端点返回 HTTP {status}：{}",
            snippet(body)
        ));
    }
    let Some(Value::Object(map)) = json else {
        return Err(format!(
            "OAuth2 Token 响应不是有效 JSON 对象：{}",
            snippet(body)
        ));
    };
    let access_token = map
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if access_token.is_empty() {
        return Err("OAuth2 Token 响应缺少 access_token".into());
    }
    let refresh_token = map
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let expires_in_secs = match map.get("expires_in") {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| {
                number
                    .as_f64()
                    .filter(|value| *value > 0.0)
                    .map(|value| value as u64)
            })
            .unwrap_or(0),
        Some(Value::String(text)) => text.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    };
    let expires_at_ms = if expires_in_secs > 0 {
        Some(now_ms.saturating_add(expires_in_secs.saturating_mul(1000)))
    } else {
        None
    };
    let token_type = map
        .get("token_type")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("Bearer")
        .to_string();
    Ok(OAuthTokenData {
        access_token,
        refresh_token,
        expires_at_ms,
        token_type,
    })
}

/* --------------- REQ-29: authorization-code / device-code boundaries --------------- */

/// Default loopback redirect port used by the authorization-code flow.
pub const OAUTH_DEFAULT_REDIRECT_PORT: u16 = 53682;
/// RFC 8628 device-code grant type.
pub const OAUTH_DEVICE_CODE_GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";

/// Normalize a user-entered loopback redirect port (0 / empty -> 53682).
pub fn resolve_oauth_redirect_port(port: u32) -> Result<u16, String> {
    if port == 0 {
        return Ok(OAUTH_DEFAULT_REDIRECT_PORT);
    }
    if !(1024..=65535).contains(&port) {
        return Err(format!(
            "OAuth 回调端口需在 1024–65535 之间（当前 {port}）；留空使用默认 {OAUTH_DEFAULT_REDIRECT_PORT}"
        ));
    }
    Ok(port as u16)
}

/// Loopback redirect URI for a bound callback port.
pub fn oauth_redirect_uri(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

/// Generate an unpredictable-enough `state` value for local CSRF protection.
pub fn oauth_random_state() -> String {
    use std::hash::{Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut out = String::new();
    for salt in 0u64..2 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (now, seq, std::process::id(), salt).hash(&mut hasher);
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

fn validate_oauth_endpoint(url: &str, label: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err(format!("{label} URL 不能为空"));
    }
    let parsed = url::Url::parse(url).map_err(|err| format!("{label} URL 无效：{err}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "{label} 仅支持 http / https，不支持 `{}`",
            parsed.scheme()
        ));
    }
    if parsed.host_str().unwrap_or("").is_empty() {
        return Err(format!("{label} URL 缺少主机名"));
    }
    Ok(url.to_string())
}

fn build_oauth_form_request(
    url: &str,
    label: &str,
    grant_type: &str,
    form: Vec<(String, String)>,
) -> Result<OAuthTokenRequest, String> {
    let url = validate_oauth_endpoint(url, label)?;
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in &form {
        serializer.append_pair(key, value);
    }
    Ok(OAuthTokenRequest {
        url,
        grant_type: grant_type.to_string(),
        body: serializer.finish(),
        form,
    })
}

/// Build the browser authorization URL (`response_type=code`) for the
/// authorization-code flow (REQ-29).
pub fn build_oauth_authorization_url(
    authorization_url: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
) -> Result<String, String> {
    build_oauth_authorization_url_pkce(
        authorization_url,
        client_id,
        redirect_uri,
        scope,
        state,
        None,
    )
}

/// Build the browser authorization URL with an optional PKCE S256 challenge
/// (`code_challenge` + `code_challenge_method=S256`).
pub fn build_oauth_authorization_url_pkce(
    authorization_url: &str,
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
    code_challenge: Option<&str>,
) -> Result<String, String> {
    let base = validate_oauth_endpoint(authorization_url, "OAuth 授权端点")?;
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("OAuth2 客户端 ID 不能为空".into());
    }
    let redirect_uri = redirect_uri.trim();
    if redirect_uri.is_empty() {
        return Err("OAuth 回调地址不能为空".into());
    }
    let state = state.trim();
    if state.is_empty() {
        return Err("OAuth state 不能为空".into());
    }
    let challenge = match code_challenge.map(str::trim).filter(|v| !v.is_empty()) {
        Some(value) => Some(validate_pkce_token(
            "PKCE code_challenge",
            value,
            43,
            128,
        )?),
        None => None,
    };
    let mut url = url::Url::parse(&base)
        .map_err(|err| format!("OAuth 授权端点 URL 无效：{err}"))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("response_type", "code");
        pairs.append_pair("client_id", client_id);
        pairs.append_pair("redirect_uri", redirect_uri);
        pairs.append_pair("state", state);
        let scope = scope.trim();
        if !scope.is_empty() {
            pairs.append_pair("scope", scope);
        }
        if let Some(challenge) = challenge {
            pairs.append_pair("code_challenge", &challenge);
            pairs.append_pair("code_challenge_method", "S256");
        }
    }
    Ok(url.to_string())
}

/// REQ-29: parse a pasted callback URL / query string / bare authorization
/// code. When the input contains `state` and `expected_state` is known it
/// must match (CSRF protection); provider `error` parameters are surfaced
/// with a readable Chinese message.
pub fn parse_oauth_callback_input(
    input: &str,
    expected_state: Option<&str>,
) -> Result<String, String> {
    let raw = input.trim();
    if raw.is_empty() {
        return Err("请粘贴回调 URL 或授权码（不能为空）".into());
    }
    let looks_like_url = raw.starts_with("http://") || raw.starts_with("https://");
    let looks_like_relative_query = raw.starts_with('/') && raw.contains('?');
    let looks_like_query = raw.starts_with('?')
        || looks_like_relative_query
        || raw.starts_with("code=")
        || raw.starts_with("error=")
        || raw.contains("&code=")
        || raw.contains("&error=");
    if looks_like_url || looks_like_query {
        let pairs: Vec<(String, String)> = if looks_like_url {
            let url = url::Url::parse(raw).map_err(|err| format!("回调 URL 无效：{err}"))?;
            url.query_pairs().into_owned().collect()
        } else {
            let query = raw
                .split_once('?')
                .map(|(_, query)| query)
                .unwrap_or(raw);
            url::form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect()
        };
        let find = |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let error = find("error");
        if !error.is_empty() {
            let desc = find("error_description");
            return Err(if desc.is_empty() {
                format!("OAuth 授权失败：{error}")
            } else {
                format!("OAuth 授权失败：{error}（{desc}）")
            });
        }
        let state = find("state");
        if let Some(expected) = expected_state.map(str::trim).filter(|s| !s.is_empty()) {
            if !state.is_empty() && state != expected {
                return Err(
                    "OAuth state 校验失败：回调中的 state 与本次授权不一致，请重新发起授权".into(),
                );
            }
        }
        let code = find("code");
        if code.trim().is_empty() {
            return Err(
                "回调 URL 中缺少 code 参数：请确认粘贴的是授权完成后的完整回调地址".into(),
            );
        }
        return Ok(code);
    }
    if raw.chars().any(|c| c.is_whitespace()) {
        return Err("授权码不能包含空白字符；请粘贴完整回调 URL 或纯授权码".into());
    }
    Ok(raw.to_string())
}

/* ----------------------- PKCE (RFC 7636) helpers ----------------------- */

/// PKCE verifier + S256 challenge pair for the authorization-code flow.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthPkce {
    /// 43-character base64url verifier (`[A-Za-z0-9_-]`).
    pub verifier: String,
    /// `BASE64URL(SHA256(ASCII(verifier)))` without padding.
    pub challenge: String,
}

/// Compute the RFC 7636 S256 code challenge for a verifier.
pub fn oauth_pkce_challenge_s256(verifier: &str) -> String {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(verifier.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
}

/// Generate a cryptographically random PKCE verifier (32 random bytes →
/// 43 base64url characters) and its S256 challenge.
pub fn oauth_pkce_pair() -> OAuthPkce {
    use base64::Engine as _;
    use ring::rand::{SecureRandom, SystemRandom};
    let mut bytes = [0u8; 32];
    let random = SystemRandom::new();
    if random.fill(&mut bytes).is_err() {
        // Extremely unlikely fallback: still produce a valid verifier shape.
        let fallback = oauth_random_state();
        bytes[..32].copy_from_slice(fallback.as_bytes());
    }
    let verifier = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let challenge = oauth_pkce_challenge_s256(&verifier);
    OAuthPkce {
        verifier,
        challenge,
    }
}

fn validate_pkce_token(label: &str, value: &str, min_len: usize, max_len: usize) -> Result<String, String> {
    let value = value.trim();
    if value.len() < min_len || value.len() > max_len {
        return Err(format!(
            "{label} 长度需在 {min_len}–{max_len} 个字符之间（RFC 7636）"
        ));
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
    {
        return Err(format!(
            "{label} 只能包含 URL 安全字符 A-Z a-z 0-9 - . _ ~"
        ));
    }
    Ok(value.to_string())
}

/// Build the `authorization_code` token request (REQ-29), optionally including
/// the PKCE `code_verifier` (RFC 7636).
pub fn build_oauth_authorization_code_token_request_pkce(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: Option<&str>,
) -> Result<OAuthTokenRequest, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("OAuth2 客户端 ID 不能为空".into());
    }
    let code = code.trim();
    if code.is_empty() {
        return Err("授权码不能为空".into());
    }
    let redirect_uri = redirect_uri.trim();
    if redirect_uri.is_empty() {
        return Err("OAuth 回调地址不能为空".into());
    }
    let mut form = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), code.to_string()),
        ("redirect_uri".to_string(), redirect_uri.to_string()),
        ("client_id".to_string(), client_id.to_string()),
    ];
    let client_secret = client_secret.trim();
    if !client_secret.is_empty() {
        form.push(("client_secret".into(), client_secret.to_string()));
    }
    if let Some(verifier) = code_verifier.map(str::trim).filter(|v| !v.is_empty()) {
        let verifier = validate_pkce_token("PKCE code_verifier", verifier, 43, 128)?;
        form.push(("code_verifier".into(), verifier));
    }
    build_oauth_form_request(token_url, "OAuth2 Token 端点", "authorization_code", form)
}

/// Build the `authorization_code` token request (REQ-29) without PKCE.
pub fn build_oauth_authorization_code_token_request(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<OAuthTokenRequest, String> {
    build_oauth_authorization_code_token_request_pkce(
        token_url,
        client_id,
        client_secret,
        code,
        redirect_uri,
        None,
    )
}

/// Build the RFC 8628 device-authorization request (REQ-29).
pub fn build_oauth_device_authorization_request(
    device_authorization_url: &str,
    client_id: &str,
    scope: &str,
) -> Result<OAuthTokenRequest, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("OAuth2 客户端 ID 不能为空".into());
    }
    let mut form = vec![("client_id".to_string(), client_id.to_string())];
    let scope = scope.trim();
    if !scope.is_empty() {
        form.push(("scope".into(), scope.to_string()));
    }
    build_oauth_form_request(
        device_authorization_url,
        "OAuth2 设备授权端点",
        "device_authorization",
        form,
    )
}

/// Build the device-code token polling request (REQ-29).
pub fn build_oauth_device_token_request(
    token_url: &str,
    client_id: &str,
    client_secret: &str,
    device_code: &str,
) -> Result<OAuthTokenRequest, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("OAuth2 客户端 ID 不能为空".into());
    }
    let device_code = device_code.trim();
    if device_code.is_empty() {
        return Err("设备码（device_code）不能为空".into());
    }
    let mut form = vec![
        (
            "grant_type".to_string(),
            OAUTH_DEVICE_CODE_GRANT_TYPE.to_string(),
        ),
        ("device_code".to_string(), device_code.to_string()),
        ("client_id".to_string(), client_id.to_string()),
    ];
    let client_secret = client_secret.trim();
    if !client_secret.is_empty() {
        form.push(("client_secret".into(), client_secret.to_string()));
    }
    build_oauth_form_request(token_url, "OAuth2 Token 端点", OAUTH_DEVICE_CODE_GRANT_TYPE, form)
}

/// Parsed RFC 8628 device-authorization response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthDeviceAuthorization {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    pub interval_secs: u64,
}

fn json_u64_field(map: &serde_json::Map<String, Value>, key: &str) -> Option<u64> {
    match map.get(key) {
        Some(Value::Number(number)) => number
            .as_u64()
            .or_else(|| number.as_f64().filter(|v| *v > 0.0).map(|v| v as u64)),
        Some(Value::String(text)) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

/// Parse the device-authorization endpoint response (REQ-29).
pub fn parse_oauth_device_authorization_response(
    status: u16,
    body: &str,
) -> Result<OAuthDeviceAuthorization, String> {
    let json: Option<Value> = if body.trim().is_empty() {
        None
    } else {
        serde_json::from_str::<Value>(body).ok()
    };
    if !(200..300).contains(&status) {
        if let Some(Value::Object(map)) = &json {
            let error = map.get("error").and_then(|v| v.as_str()).unwrap_or("");
            let desc = map
                .get("error_description")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !error.is_empty() || !desc.is_empty() {
                let detail = match (error.is_empty(), desc.is_empty()) {
                    (false, false) => format!("{error}（{desc}）"),
                    (false, true) => error.to_string(),
                    (true, false) => desc.to_string(),
                    _ => String::new(),
                };
                return Err(format!("OAuth2 设备授权端点返回 HTTP {status}：{detail}"));
            }
        }
        return Err(format!(
            "OAuth2 设备授权端点返回 HTTP {status}：{}",
            snippet(body)
        ));
    }
    let Some(Value::Object(map)) = json else {
        return Err(format!(
            "OAuth2 设备授权响应不是有效 JSON 对象：{}",
            snippet(body)
        ));
    };
    let text = |key: &str| {
        map.get(key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string()
    };
    let device_code = text("device_code");
    let user_code = text("user_code");
    let verification_uri = text("verification_uri");
    if device_code.is_empty() {
        return Err("OAuth2 设备授权响应缺少 device_code".into());
    }
    if user_code.is_empty() {
        return Err("OAuth2 设备授权响应缺少 user_code".into());
    }
    if verification_uri.is_empty() {
        return Err("OAuth2 设备授权响应缺少 verification_uri".into());
    }
    let verification_uri_complete = map
        .get("verification_uri_complete")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let expires_in = json_u64_field(&map, "expires_in")
        .filter(|v| *v > 0)
        .unwrap_or(900);
    let interval_secs = json_u64_field(&map, "interval")
        .filter(|v| *v > 0)
        .unwrap_or(5)
        .clamp(1, 60);
    Ok(OAuthDeviceAuthorization {
        device_code,
        user_code,
        verification_uri,
        verification_uri_complete,
        expires_in,
        interval_secs,
    })
}

/// Classification of a device-code token polling response (REQ-29).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OAuthDeviceTokenPoll {
    Pending,
    SlowDown,
    Token(OAuthTokenData),
    Denied,
    Expired,
    Failed(String),
}

/// Classify the token endpoint response while polling for a device code.
pub fn classify_oauth_device_token_response(
    status: u16,
    body: &str,
    now_ms: u64,
) -> OAuthDeviceTokenPoll {
    if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body) {
        if let Some(error) = map
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
        {
            return match error {
                "authorization_pending" => OAuthDeviceTokenPoll::Pending,
                "slow_down" => OAuthDeviceTokenPoll::SlowDown,
                "access_denied" => OAuthDeviceTokenPoll::Denied,
                "expired_token" => OAuthDeviceTokenPoll::Expired,
                other => {
                    let desc = map
                        .get("error_description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    OAuthDeviceTokenPoll::Failed(if desc.is_empty() {
                        format!("设备码轮询失败：{other}")
                    } else {
                        format!("设备码轮询失败：{other}（{desc}）")
                    })
                }
            };
        }
    }
    match parse_oauth_token_response(status, body, now_ms) {
        Ok(data) => OAuthDeviceTokenPoll::Token(data),
        Err(err) => OAuthDeviceTokenPoll::Failed(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_authorization_code_and_device_flow_helpers() {
        // Redirect port normalization + redirect URI.
        assert_eq!(resolve_oauth_redirect_port(0), Ok(OAUTH_DEFAULT_REDIRECT_PORT));
        assert_eq!(resolve_oauth_redirect_port(8080), Ok(8080));
        assert!(resolve_oauth_redirect_port(80).is_err());
        assert_eq!(oauth_redirect_uri(53682), "http://127.0.0.1:53682/callback");
        let state_a = oauth_random_state();
        let state_b = oauth_random_state();
        assert_eq!(state_a.len(), 32);
        assert_ne!(state_a, state_b);

        // Authorization URL keeps existing query params and encodes values.
        let url = build_oauth_authorization_url(
            "https://auth.example.com/authorize?prompt=consent",
            "client 1",
            "http://127.0.0.1:53682/callback",
            "read profile",
            "state-123",
        )
        .unwrap();
        assert!(url.starts_with("https://auth.example.com/authorize?prompt=consent&"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("client_id=client+1"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A53682%2Fcallback"));
        assert!(url.contains("state=state-123"));
        assert!(url.contains("scope=read+profile"));
        assert!(build_oauth_authorization_url("ftp://x/authorize", "c", "r", "", "s").is_err());
        assert!(build_oauth_authorization_url("https://a/authorize", "", "r", "", "s").is_err());

        // Callback parsing: full URL, query string, bare code, state mismatch, error.
        assert_eq!(
            parse_oauth_callback_input(
                "http://127.0.0.1:53682/callback?code=abc123&state=state-123",
                Some("state-123")
            ),
            Ok("abc123".into())
        );
        assert_eq!(
            parse_oauth_callback_input("?code=xyz&state=s1", Some("s1")),
            Ok("xyz".into())
        );
        assert_eq!(parse_oauth_callback_input("bare-code", Some("s1")), Ok("bare-code".into()));
        let mismatch = parse_oauth_callback_input(
            "http://127.0.0.1:53682/callback?code=abc&state=wrong",
            Some("state-123"),
        )
        .unwrap_err();
        assert!(mismatch.contains("state 校验失败"));
        let denied = parse_oauth_callback_input(
            "http://127.0.0.1:53682/callback?error=access_denied&error_description=user+denied",
            Some("state-123"),
        )
        .unwrap_err();
        assert!(denied.contains("access_denied"));
        assert!(denied.contains("user denied"));
        assert!(parse_oauth_callback_input(
            "http://127.0.0.1:53682/callback?state=s1",
            Some("s1")
        )
        .unwrap_err()
        .contains("缺少 code"));
        assert!(parse_oauth_callback_input("  ", None).is_err());
        assert!(parse_oauth_callback_input("has space", None).is_err());

        // Authorization-code token request (authorization_code grant).
        let req = build_oauth_authorization_code_token_request(
            "https://auth.example.com/token",
            "client-1",
            "s3cr3t",
            "abc123",
            "http://127.0.0.1:53682/callback",
        )
        .unwrap();
        assert_eq!(req.grant_type, "authorization_code");
        assert_eq!(
            req.form,
            vec![
                ("grant_type".into(), "authorization_code".into()),
                ("code".into(), "abc123".into()),
                (
                    "redirect_uri".into(),
                    "http://127.0.0.1:53682/callback".into()
                ),
                ("client_id".into(), "client-1".into()),
                ("client_secret".into(), "s3cr3t".into()),
            ]
        );
        assert!(req.body.contains("grant_type=authorization_code"));
        assert!(build_oauth_authorization_code_token_request(
            "https://a/token", "c", "", "code", ""
        )
        .is_err());

        // Device authorization request + response parsing.
        let device_req = build_oauth_device_authorization_request(
            "https://auth.example.com/device",
            "client-1",
            "read profile",
        )
        .unwrap();
        assert_eq!(
            device_req.form,
            vec![
                ("client_id".into(), "client-1".into()),
                ("scope".into(), "read profile".into()),
            ]
        );
        let device = parse_oauth_device_authorization_response(
            200,
            r#"{"device_code":"dev-1","user_code":"ABCD-1234","verification_uri":"https://auth.example.com/device","expires_in":600,"interval":5}"#,
        )
        .unwrap();
        assert_eq!(device.device_code, "dev-1");
        assert_eq!(device.user_code, "ABCD-1234");
        assert_eq!(device.verification_uri, "https://auth.example.com/device");
        assert_eq!(device.expires_in, 600);
        assert_eq!(device.interval_secs, 5);
        let defaults = parse_oauth_device_authorization_response(
            200,
            r#"{"device_code":"d","user_code":"U","verification_uri":"https://a/d"}"#,
        )
        .unwrap();
        assert_eq!(defaults.expires_in, 900);
        assert_eq!(defaults.interval_secs, 5);
        assert!(parse_oauth_device_authorization_response(
            400,
            r#"{"error":"invalid_client","error_description":"bad client"}"#
        )
        .unwrap_err()
        .contains("invalid_client"));
        assert!(parse_oauth_device_authorization_response(200, r#"{"user_code":"U"}"#)
            .unwrap_err()
            .contains("device_code"));

        // Device token polling request + response classification.
        let poll_req = build_oauth_device_token_request(
            "https://auth.example.com/token",
            "client-1",
            "",
            "dev-1",
        )
        .unwrap();
        assert_eq!(poll_req.grant_type, OAUTH_DEVICE_CODE_GRANT_TYPE);
        assert!(poll_req.body.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"));
        assert!(poll_req.body.contains("device_code=dev-1"));
        assert_eq!(
            classify_oauth_device_token_response(
                400,
                r#"{"error":"authorization_pending"}"#,
                1_000
            ),
            OAuthDeviceTokenPoll::Pending
        );
        assert_eq!(
            classify_oauth_device_token_response(400, r#"{"error":"slow_down"}"#, 1_000),
            OAuthDeviceTokenPoll::SlowDown
        );
        assert_eq!(
            classify_oauth_device_token_response(400, r#"{"error":"access_denied"}"#, 1_000),
            OAuthDeviceTokenPoll::Denied
        );
        assert_eq!(
            classify_oauth_device_token_response(400, r#"{"error":"expired_token"}"#, 1_000),
            OAuthDeviceTokenPoll::Expired
        );
        assert!(matches!(
            classify_oauth_device_token_response(400, r#"{"error":"boom"}"#, 1_000),
            OAuthDeviceTokenPoll::Failed(message) if message.contains("boom")
        ));
        match classify_oauth_device_token_response(
            200,
            r#"{"access_token":"device-tok","refresh_token":"r2","expires_in":3600}"#,
            1_000,
        ) {
            OAuthDeviceTokenPoll::Token(token) => {
                assert_eq!(token.access_token, "device-tok");
                assert_eq!(token.refresh_token.as_deref(), Some("r2"));
                assert_eq!(token.expires_at_ms, Some(3_601_000));
            }
            other => panic!("expected token, got {other:?}"),
        }
    }

    #[test]
    fn oauth_request_builder_switches_grants_and_validates_inputs() {
        // Missing access token -> client_credentials with secret + scope.
        let req = build_oauth_token_request(
            "https://auth.example.com/token",
            "client-1",
            "s3cr3t+value",
            "read write",
            "",
            "",
            0,
            1_000,
        )
        .unwrap();
        assert_eq!(req.grant_type, "client_credentials");
        assert_eq!(
            req.form,
            vec![
                ("grant_type".into(), "client_credentials".into()),
                ("client_id".into(), "client-1".into()),
                ("client_secret".into(), "s3cr3t+value".into()),
                ("scope".into(), "read write".into()),
            ]
        );
        assert!(req.body.contains("grant_type=client_credentials"));
        assert!(req.body.contains("scope=read+write"));
        assert!(req.body.contains("client_secret=s3cr3t%2Bvalue"));

        // Valid non-expired access token + refresh token -> still refresh grant
        // is only selected when a refresh is actually needed by callers, but the
        // builder itself uses refresh_token when provided together with expiry.
        let req = build_oauth_token_request(
            "https://auth.example.com/token",
            "client-1",
            "",
            "",
            "refresh-1",
            "old-token",
            1_000_000,
            999_000_000, // expired
        )
        .unwrap();
        assert_eq!(req.grant_type, "refresh_token");
        assert_eq!(
            req.form,
            vec![
                ("grant_type".into(), "refresh_token".into()),
                ("refresh_token".into(), "refresh-1".into()),
                ("client_id".into(), "client-1".into()),
            ]
        );
        assert!(req.body.contains("refresh_token=refresh-1"));

        // Empty token with refresh token also uses refresh_token grant.
        let req = build_oauth_token_request(
            "http://127.0.0.1:8080/token",
            "client-2",
            "",
            "",
            "refresh-2",
            "",
            0,
            500,
        )
        .unwrap();
        assert_eq!(req.grant_type, "refresh_token");

        // Validation errors.
        assert!(build_oauth_token_request("", "id", "", "", "", "", 0, 0)
            .unwrap_err()
            .contains("不能为空"));
        assert!(build_oauth_token_request("ftp://x/token", "id", "", "", "", "", 0, 0)
            .unwrap_err()
            .contains("仅支持 http / https"));
        assert!(build_oauth_token_request("not a url", "id", "", "", "", "", 0, 0)
            .unwrap_err()
            .contains("URL 无效"));
        assert!(build_oauth_token_request("https://auth/token", "  ", "", "", "", "", 0, 0)
            .unwrap_err()
            .contains("客户端 ID 不能为空"));
    }

    #[test]
    fn oauth_token_response_parses_expiry_refresh_and_errors() {
        let now = 1_800_000_000_000u64;
        let data = parse_oauth_token_response(
            200,
            r#"{"access_token":"tok-1","token_type":"Bearer","expires_in":3600,"refresh_token":"r-2"}"#,
            now,
        )
        .unwrap();
        assert_eq!(data.access_token, "tok-1");
        assert_eq!(data.refresh_token.as_deref(), Some("r-2"));
        assert_eq!(data.expires_at_ms, Some(now + 3_600_000));
        assert_eq!(data.token_type, "Bearer");

        // expires_in as string, no refresh token, default token type.
        let data = parse_oauth_token_response(
            200,
            r#"{"access_token":"tok-2","expires_in":"60"}"#,
            now,
        )
        .unwrap();
        assert_eq!(data.expires_at_ms, Some(now + 60_000));
        assert_eq!(data.refresh_token, None);
        assert_eq!(data.token_type, "Bearer");

        // No expires_in -> unknown expiry (0 in cache).
        let data = parse_oauth_token_response(200, r#"{"access_token":"tok-3"}"#, now).unwrap();
        assert_eq!(data.expires_at_ms, None);

        // Error responses.
        let err = parse_oauth_token_response(
            401,
            r#"{"error":"invalid_client","error_description":"bad secret"}"#,
            now,
        )
        .unwrap_err();
        assert!(err.contains("HTTP 401"));
        assert!(err.contains("invalid_client"));
        assert!(err.contains("bad secret"));
        let err = parse_oauth_token_response(500, "boom", now).unwrap_err();
        assert!(err.contains("HTTP 500"));
        assert!(err.contains("boom"));
        assert!(parse_oauth_token_response(200, "not json", now)
            .unwrap_err()
            .contains("不是有效 JSON"));
        assert!(parse_oauth_token_response(200, r#"{"token_type":"Bearer"}"#, now)
            .unwrap_err()
            .contains("缺少 access_token"));

        // Refresh decision: missing token, within 30s skew, or expired.
        assert!(oauth_token_needs_refresh("", 0, now));
        assert!(oauth_token_needs_refresh("tok", 0, now) == false);
        assert!(oauth_token_needs_refresh("tok", now + 29_000, now));
        assert!(oauth_token_needs_refresh("tok", now + 31_000, now) == false);
        assert!(oauth_token_needs_refresh("tok", now - 1, now));
    }

    #[test]
    fn oauth_pkce_s256_verifier_challenge_and_flow_parameters() {
        // RFC 7636 Appendix B reference vector.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(
            oauth_pkce_challenge_s256(verifier),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let pair = oauth_pkce_pair();
        assert_eq!(pair.verifier.len(), 43);
        assert_eq!(pair.challenge, oauth_pkce_challenge_s256(&pair.verifier));
        assert!(pair
            .verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')));
        let pair2 = oauth_pkce_pair();
        assert_ne!(pair.verifier, pair2.verifier);

        // Authorization URL includes S256 challenge only when requested.
        let plain = build_oauth_authorization_url(
            "https://auth.example.com/authorize",
            "client-1",
            "http://127.0.0.1:53682/callback",
            "read",
            "state-1",
        )
        .unwrap();
        assert!(!plain.contains("code_challenge"));
        let pkce_url = build_oauth_authorization_url_pkce(
            "https://auth.example.com/authorize?prompt=consent",
            "client-1",
            "http://127.0.0.1:53682/callback",
            "read",
            "state-1",
            Some(&pair.challenge),
        )
        .unwrap();
        assert!(pkce_url.contains("prompt=consent"));
        assert!(pkce_url.contains(&format!("code_challenge={}", pair.challenge)));
        assert!(pkce_url.contains("code_challenge_method=S256"));
        assert!(build_oauth_authorization_url_pkce(
            "https://auth.example.com/authorize",
            "client-1",
            "http://127.0.0.1:53682/callback",
            "",
            "s",
            Some("too-short"),
        )
        .unwrap_err()
        .contains("PKCE code_challenge"));
        assert!(build_oauth_authorization_url_pkce(
            "https://auth.example.com/authorize",
            "client-1",
            "http://127.0.0.1:53682/callback",
            "",
            "s",
            Some(&"a".repeat(44).replace('a', "!")),
        )
        .is_err());

        // Token request carries code_verifier (including public clients without secret).
        let token_req = build_oauth_authorization_code_token_request_pkce(
            "https://auth.example.com/token",
            "client-1",
            "",
            "code-1",
            "http://127.0.0.1:53682/callback",
            Some(&pair.verifier),
        )
        .unwrap();
        assert!(token_req
            .form
            .iter()
            .any(|(k, v)| k == "code_verifier" && v == &pair.verifier));
        assert!(!token_req.form.iter().any(|(k, _)| k == "client_secret"));
        assert!(token_req
            .body
            .contains(&format!("code_verifier={}", pair.verifier)));
        let without_pkce = build_oauth_authorization_code_token_request(
            "https://auth.example.com/token",
            "client-1",
            "secret",
            "code-1",
            "http://127.0.0.1:53682/callback",
        )
        .unwrap();
        assert!(!without_pkce.form.iter().any(|(k, _)| k == "code_verifier"));
        assert!(build_oauth_authorization_code_token_request_pkce(
            "https://auth.example.com/token",
            "client-1",
            "secret",
            "code-1",
            "http://127.0.0.1:53682/callback",
            Some("short"),
        )
        .unwrap_err()
        .contains("PKCE code_verifier"));
    }
}
