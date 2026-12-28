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

#[cfg(test)]
mod tests {
    use super::*;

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
}
