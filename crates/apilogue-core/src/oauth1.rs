//! REQ-13: OAuth 1.0a HMAC-SHA1 request signing for the `OAuth 1.0a` auth kind.

use base64::Engine as _;
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuth1Config {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub token: String,
    pub token_secret: String,
    /// Optional `realm` header parameter (not included in the signature).
    pub realm: String,
}

/// Random OAuth nonce (URL-safe base64, 22 chars for 16 random bytes).
pub fn oauth1_nonce() -> String {
    let mut bytes = [0u8; 16];
    if SystemRandom::new().fill(&mut bytes).is_ok() {
        return base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    }
    // Extremely unlikely fallback: timestamp nanos.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}")
}

/// Current Unix timestamp in seconds as a decimal string.
pub fn oauth1_timestamp_now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

/// RFC 5849 §3.6 percent-encoding (RFC 3986 unreserved characters only).
fn percent_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn header_quote(value: &str) -> String {
    percent_encode(value.as_bytes())
}

fn base_url(parsed: &url::Url) -> String {
    let scheme = parsed.scheme();
    let host = parsed.host_str().unwrap_or("");
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let port = parsed.port().map(|p| format!(":{p}")).unwrap_or_default();
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    format!("{scheme}://{host}{port}{path}")
}

fn is_form_urlencoded(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("content-type")
            && value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
    })
}

/// Sign a request with OAuth 1.0a `HMAC-SHA1` and insert the `Authorization`
/// header. `body` contributes only when the `Content-Type` is
/// `application/x-www-form-urlencoded` (per RFC 5849 §3.4.1.3.1).
pub fn sign_oauth1(
    method: &str,
    url: &str,
    headers: &mut Vec<(String, String)>,
    body: Option<&[u8]>,
    config: &OAuth1Config,
    timestamp: &str,
    nonce: &str,
) -> Result<(), String> {
    let consumer_key = config.consumer_key.trim();
    let consumer_secret = config.consumer_secret.trim();
    if consumer_key.is_empty() {
        return Err("OAuth 1.0a Consumer Key 为空".into());
    }
    if consumer_secret.is_empty() {
        return Err("OAuth 1.0a Consumer Secret 为空".into());
    }
    if timestamp.trim().is_empty() || nonce.trim().is_empty() {
        return Err("OAuth 1.0a timestamp / nonce 不能为空".into());
    }
    let parsed = url::Url::parse(url).map_err(|err| format!("OAuth 1.0a 无法解析 URL：{err}"))?;
    if parsed.host_str().is_none() {
        return Err("OAuth 1.0a 签名 URL 缺少主机名".into());
    }
    let method_upper = method.trim().to_ascii_uppercase();
    let token = config.token.trim();
    let token_secret = config.token_secret.trim();

    let mut params: Vec<(String, String)> = Vec::new();
    for (key, value) in parsed.query_pairs() {
        if key == "oauth_signature" {
            continue;
        }
        params.push((key.to_string(), value.to_string()));
    }
    if is_form_urlencoded(headers) {
        if let Some(body) = body {
            for (key, value) in url::form_urlencoded::parse(body) {
                if key == "oauth_signature" {
                    continue;
                }
                params.push((key.to_string(), value.to_string()));
            }
        }
    }
    params.push(("oauth_consumer_key".into(), consumer_key.to_string()));
    params.push(("oauth_nonce".into(), nonce.to_string()));
    params.push(("oauth_signature_method".into(), "HMAC-SHA1".into()));
    params.push(("oauth_timestamp".into(), timestamp.trim().to_string()));
    if !token.is_empty() {
        params.push(("oauth_token".into(), token.to_string()));
    }
    params.push(("oauth_version".into(), "1.0".into()));

    let mut encoded: Vec<(String, String)> = params
        .iter()
        .map(|(key, value)| (percent_encode(key.as_bytes()), percent_encode(value.as_bytes())))
        .collect();
    encoded.sort();
    let parameter_string = encoded
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let base_string = format!(
        "{}&{}&{}",
        method_upper,
        percent_encode(base_url(&parsed).as_bytes()),
        percent_encode(parameter_string.as_bytes())
    );
    let signing_key = format!(
        "{}&{}",
        percent_encode(consumer_secret.as_bytes()),
        percent_encode(token_secret.as_bytes())
    );
    let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, signing_key.as_bytes());
    let signature = base64::engine::general_purpose::STANDARD
        .encode(hmac::sign(&key, base_string.as_bytes()).as_ref());

    let mut header = String::from("OAuth ");
    let realm = config.realm.trim();
    let mut parts: Vec<String> = Vec::new();
    if !realm.is_empty() {
        parts.push(format!("realm=\"{}\"", header_quote(realm)));
    }
    parts.push(format!("oauth_consumer_key=\"{}\"", header_quote(consumer_key)));
    parts.push(format!("oauth_nonce=\"{}\"", header_quote(nonce.trim())));
    parts.push("oauth_signature_method=\"HMAC-SHA1\"".into());
    parts.push(format!(
        "oauth_timestamp=\"{}\"",
        header_quote(timestamp.trim())
    ));
    if !token.is_empty() {
        parts.push(format!("oauth_token=\"{}\"", header_quote(token)));
    }
    parts.push("oauth_version=\"1.0\"".into());
    parts.push(format!(
        "oauth_signature=\"{}\"",
        header_quote(&signature)
    ));
    header.push_str(&parts.join(", "));
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
    headers.push(("Authorization".into(), header));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth1_matches_twitter_hmac_sha1_reference_vector() {
        let config = OAuth1Config {
            consumer_key: "xvz1evFS4wEEPTGEFPHBog".into(),
            consumer_secret: "kAcSOqF21Fu85e7zjz7ZN2U4ZRhfV3WpwPAoE3Z7kBw".into(),
            token: "370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb".into(),
            token_secret: "LswwdoUaIvS8ltyTt5jkRh4J50vUPVVHtR2YPi5kE".into(),
            realm: String::new(),
        };
        let mut headers = vec![(
            "Content-Type".into(),
            "application/x-www-form-urlencoded".into(),
        )];
        sign_oauth1(
            "POST",
            "https://api.twitter.com/1.1/statuses/update.json?include_entities=true",
            &mut headers,
            Some(
                b"status=Hello%20Ladies%20%2b%20Gentlemen%2c%20a%20signed%20OAuth%20request%21",
            ),
            &config,
            "1318622958",
            "kYjzVBB8Y0ZFabxSWbWovY3uYSQ2pTgmZeNu2VS4cg",
        )
        .unwrap();
        let auth = headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .map(|(_, value)| value.as_str())
            .unwrap();
        assert!(auth.starts_with("OAuth "), "{auth}");
        assert!(
            auth.contains("oauth_signature=\"hCtSmYh%2BiHYCEqBWrE7C7hYmtUk%3D\""),
            "unexpected signature header: {auth}"
        );
        assert!(auth.contains("oauth_consumer_key=\"xvz1evFS4wEEPTGEFPHBog\""));
        assert!(auth.contains("oauth_token=\"370773112-GmHxMAgYyLbNEtIKZeRNFsMKPR9EyMZeS9weJAEb\""));
        assert!(auth.contains("oauth_version=\"1.0\""));
    }

    #[test]
    fn oauth1_handles_realm_query_params_non_form_body_and_http_default_port() {
        let config = OAuth1Config {
            consumer_key: "key".into(),
            consumer_secret: "secret".into(),
            token: String::new(),
            token_secret: String::new(),
            realm: "Example".into(),
        };
        let mut headers = vec![("Content-Type".into(), "application/json".into())];
        sign_oauth1(
            "get",
            "http://example.com:80/resource?b=2&a=1",
            &mut headers,
            Some(b"{\"ignored\":true}"),
            &config,
            "1700000000",
            "nonce-1",
        )
        .unwrap();
        let auth = headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .unwrap()
            .1
            .clone();
        assert!(auth.starts_with("OAuth realm=\"Example\", "));
        assert!(auth.contains("oauth_consumer_key=\"key\""));
        assert!(!auth.contains("oauth_token="));
        assert!(auth.contains("oauth_signature=\""));

        // Same request with a different nonce yields a different signature.
        let mut other_headers = vec![("Content-Type".into(), "application/json".into())];
        sign_oauth1(
            "GET",
            "http://example.com:80/resource?a=1&b=2",
            &mut other_headers,
            Some(b"{\"ignored\":true}"),
            &config,
            "1700000000",
            "nonce-2",
        )
        .unwrap();
        let other_auth = other_headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .unwrap()
            .1
            .clone();
        assert_ne!(auth, other_auth);
        assert!(oauth1_nonce().len() >= 16);
        assert!(oauth1_timestamp_now().parse::<u64>().is_ok());
    }

    #[test]
    fn oauth1_rejects_missing_credentials_and_invalid_url() {
        let mut headers = Vec::new();
        let mut config = OAuth1Config {
            consumer_key: "key".into(),
            consumer_secret: "secret".into(),
            token: String::new(),
            token_secret: String::new(),
            realm: String::new(),
        };
        assert!(sign_oauth1("GET", "https://example.com/", &mut headers, None, &config, "1", "n").is_ok());
        config.consumer_key.clear();
        assert!(sign_oauth1("GET", "https://example.com/", &mut headers, None, &config, "1", "n").is_err());
        config.consumer_key = "key".into();
        config.consumer_secret.clear();
        assert!(sign_oauth1("GET", "https://example.com/", &mut headers, None, &config, "1", "n").is_err());
        config.consumer_secret = "secret".into();
        assert!(sign_oauth1("GET", "https://example.com/", &mut headers, None, &config, "", "n").is_err());
        assert!(sign_oauth1("GET", "https://example.com/", &mut headers, None, &config, "1", "").is_err());
        assert!(sign_oauth1("GET", "not a url", &mut headers, None, &config, "1", "n").is_err());
    }
}
