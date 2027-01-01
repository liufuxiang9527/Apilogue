//! REQ-13: Hawk authentication (`hawk.1.header`) request signing.
//!
//! Implements the HMAC-SHA256 / HMAC-SHA1 header authentication scheme from
//! `@hapi/hawk`: normalized header string, optional payload hash and
//! `Authorization: Hawk ...` header generation.

use base64::Engine as _;
use ring::digest;
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HawkCredentials {
    pub id: String,
    /// Shared Hawk auth key (encrypted at rest).
    pub key: String,
    /// `sha256` (default) or `sha1`.
    pub algorithm: String,
    /// Optional application-specific `ext` attribute.
    pub ext: String,
}

impl Default for HawkCredentials {
    fn default() -> Self {
        Self {
            id: String::new(),
            key: String::new(),
            algorithm: "sha256".into(),
            ext: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HawkAlgorithm {
    Sha256,
    Sha1,
}

impl HawkAlgorithm {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "sha256" | "sha-256" => Ok(HawkAlgorithm::Sha256),
            "sha1" | "sha-1" => Ok(HawkAlgorithm::Sha1),
            other => Err(format!(
                "不支持的 Hawk 算法 `{other}`（支持 sha256 / sha1）"
            )),
        }
    }

    fn hmac_key(self, key: &[u8]) -> hmac::Key {
        match self {
            HawkAlgorithm::Sha256 => hmac::Key::new(hmac::HMAC_SHA256, key),
            HawkAlgorithm::Sha1 => {
                hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, key)
            }
        }
    }

    fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            HawkAlgorithm::Sha256 => digest::digest(&digest::SHA256, data).as_ref().to_vec(),
            HawkAlgorithm::Sha1 => {
                digest::digest(&digest::SHA1_FOR_LEGACY_USE_ONLY, data)
                    .as_ref()
                    .to_vec()
            }
        }
    }

    fn mac(self, key: &[u8], data: &[u8]) -> String {
        let key = self.hmac_key(key);
        base64::engine::general_purpose::STANDARD.encode(hmac::sign(&key, data).as_ref())
    }
}

/// Current Unix timestamp in seconds as a decimal string.
pub fn hawk_timestamp_now() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into())
}

/// Random URL-safe nonce (20 chars).
pub fn hawk_nonce() -> String {
    let mut bytes = [0u8; 15];
    if SystemRandom::new().fill(&mut bytes).is_ok() {
        return base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:020x}")
}

fn parse_content_type(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .and_then(|(_, value)| value.split(';').next())
        .map(|value| value.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn escape_ext_normalized(ext: &str) -> String {
    ext.replace('\\', "\\\\").replace('\n', "\\n")
}

fn escape_header_attribute(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Hawk payload hash (`hash` attribute): base64 of H(algorithm) over
/// `hawk.1.payload\n{contentType}\n{payload}\n`.
pub fn hawk_payload_hash(
    algorithm: &str,
    payload: &[u8],
    content_type: &str,
) -> Result<String, String> {
    let alg = HawkAlgorithm::parse(algorithm)?;
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let mut input = Vec::with_capacity(payload.len() + 64);
    input.extend_from_slice(b"hawk.1.payload\n");
    input.extend_from_slice(content_type.as_bytes());
    input.push(b'\n');
    input.extend_from_slice(payload);
    input.push(b'\n');
    Ok(base64::engine::general_purpose::STANDARD.encode(alg.digest(&input)))
}

fn resource_from_url(parsed: &url::Url) -> String {
    let mut resource = if parsed.path().is_empty() {
        "/".to_string()
    } else {
        parsed.path().to_string()
    };
    if let Some(query) = parsed.query() {
        resource.push('?');
        resource.push_str(query);
    }
    resource
}

/// Build the `hawk.1.header` normalized string for a request.
pub fn hawk_normalized_string(
    method: &str,
    url: &str,
    payload_hash: Option<&str>,
    ext: &str,
    timestamp: &str,
    nonce: &str,
) -> Result<String, String> {
    if timestamp.trim().is_empty() || nonce.trim().is_empty() {
        return Err("Hawk timestamp / nonce 不能为空".into());
    }
    let parsed = url::Url::parse(url).map_err(|err| format!("Hawk 无法解析 URL：{err}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "Hawk 签名 URL 缺少主机名".to_string())?;
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    let port = parsed
        .port()
        .unwrap_or_else(|| if parsed.scheme() == "https" { 443 } else { 80 });
    let mut normalized = format!(
        "hawk.1.header\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        timestamp.trim(),
        nonce.trim(),
        method.trim().to_ascii_uppercase(),
        resource_from_url(&parsed),
        host,
        port,
        payload_hash.unwrap_or("")
    );
    if !ext.is_empty() {
        normalized.push_str(&escape_ext_normalized(ext));
    }
    normalized.push('\n');
    Ok(normalized)
}

/// Sign a request with Hawk and insert the `Authorization: Hawk ...` header.
/// When `body` is `Some`, its payload hash is included in the `hash` attribute
/// (matching `@hapi/hawk` semantics: `Some(&[])` hashes an empty payload while
/// `None` omits the payload hash entirely).
pub fn sign_hawk(
    method: &str,
    url: &str,
    headers: &mut Vec<(String, String)>,
    body: Option<&[u8]>,
    credentials: &HawkCredentials,
    timestamp: &str,
    nonce: &str,
) -> Result<(), String> {
    let id = credentials.id.trim();
    let key = credentials.key.trim();
    if id.is_empty() {
        return Err("Hawk Auth ID 为空".into());
    }
    if key.is_empty() {
        return Err("Hawk Auth Key 为空".into());
    }
    let algorithm = HawkAlgorithm::parse(&credentials.algorithm)?;
    let content_type = parse_content_type(headers);
    let payload_hash = match body {
        Some(bytes) => Some(hawk_payload_hash(&credentials.algorithm, bytes, &content_type)?),
        None => None,
    };
    let ext = credentials.ext.as_str();
    let normalized = hawk_normalized_string(
        method,
        url,
        payload_hash.as_deref(),
        ext,
        timestamp,
        nonce,
    )?;
    let mac = algorithm.mac(key.as_bytes(), normalized.as_bytes());
    let mut header = format!(
        "Hawk id=\"{}\", ts=\"{}\", nonce=\"{}\"",
        escape_header_attribute(id),
        timestamp.trim(),
        escape_header_attribute(nonce.trim())
    );
    if let Some(hash) = payload_hash.as_deref().filter(|hash| !hash.is_empty()) {
        header.push_str(&format!(", hash=\"{hash}\""));
    }
    if !ext.is_empty() {
        header.push_str(&format!(
            ", ext=\"{}\"",
            escape_header_attribute(ext)
        ));
    }
    header.push_str(&format!(", mac=\"{mac}\""));
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("authorization"));
    headers.push(("Authorization".into(), header));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hawk_matches_official_hapi_sha256_and_sha1_vectors() {
        // Official @hapi/hawk test/client.js vectors.
        let creds = HawkCredentials {
            id: "123456".into(),
            key: "2983d45yun89q".into(),
            algorithm: "sha256".into(),
            ext: "Bazinga!".into(),
        };
        let mut headers = vec![("Content-Type".into(), "text/plain".into())];
        sign_hawk(
            "POST",
            "https://example.net/somewhere/over/the/rainbow",
            &mut headers,
            Some(b"something to write about"),
            &creds,
            "1353809207",
            "Ygvqdz",
        )
        .unwrap();
        let auth = headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .unwrap()
            .1
            .clone();
        assert_eq!(
            auth,
            "Hawk id=\"123456\", ts=\"1353809207\", nonce=\"Ygvqdz\", hash=\"2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY=\", ext=\"Bazinga!\", mac=\"q1CwFoSHzPZSkbIvl0oYlD+91rBUEvFk763nMjMndj8=\""
        );

        let sha1 = HawkCredentials {
            algorithm: "sha1".into(),
            ..creds.clone()
        };
        let mut headers = Vec::new();
        sign_hawk(
            "POST",
            "http://example.net/somewhere/over/the/rainbow",
            &mut headers,
            Some(b"something to write about"),
            &sha1,
            "1353809207",
            "Ygvqdz",
        )
        .unwrap();
        assert_eq!(
            headers
                .iter()
                .find(|(name, _)| name == "Authorization")
                .unwrap()
                .1,
            "Hawk id=\"123456\", ts=\"1353809207\", nonce=\"Ygvqdz\", hash=\"bsvY3IfUllw6V5rvk4tStEvpBhE=\", ext=\"Bazinga!\", mac=\"qbf1ZPG/r/e06F4ht+T77LXi5vw=\""
        );

        let no_ext = HawkCredentials {
            ext: String::new(),
            ..creds.clone()
        };
        let mut headers = vec![("Content-Type".into(), "text/plain".into())];
        sign_hawk(
            "POST",
            "https://example.net/somewhere/over/the/rainbow",
            &mut headers,
            Some(b"something to write about"),
            &no_ext,
            "1353809207",
            "Ygvqdz",
        )
        .unwrap();
        assert_eq!(
            headers
                .iter()
                .find(|(name, _)| name == "Authorization")
                .unwrap()
                .1,
            "Hawk id=\"123456\", ts=\"1353809207\", nonce=\"Ygvqdz\", hash=\"2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY=\", mac=\"HTgtd0jPI6E4izx8e4OHdO36q00xFCU0FolNq3RiCYs=\""
        );

        let mut headers = vec![("Content-Type".into(), "text/plain".into())];
        sign_hawk(
            "POST",
            "https://example.net/somewhere/over/the/rainbow",
            &mut headers,
            Some(b""),
            &no_ext,
            "1353809207",
            "Ygvqdz",
        )
        .unwrap();
        assert_eq!(
            headers
                .iter()
                .find(|(name, _)| name == "Authorization")
                .unwrap()
                .1,
            "Hawk id=\"123456\", ts=\"1353809207\", nonce=\"Ygvqdz\", hash=\"q/t+NNAkQZNlq/aAD6PlexImwQTxwgT2MahfTa9XRLA=\", mac=\"U5k16YEzn3UnBHKeBzsDXn067Gu3R4YaY6xOt9PYRZM=\""
        );
    }

    #[test]
    fn hawk_normalized_payload_hash_and_validation() {
        assert_eq!(
            hawk_normalized_string(
                "GET",
                "http://example.com:8080/resource/something",
                None,
                "",
                "1357747017",
                "k3k4j5"
            )
            .unwrap(),
            "hawk.1.header\n1357747017\nk3k4j5\nGET\n/resource/something\nexample.com\n8080\n\n\n"
        );
        assert_eq!(
            hawk_normalized_string(
                "GET",
                "https://example.com/resource/something?x=1",
                Some("U4MKKSmiVxk37JCCrAVIjV/OhB3y+NdwoCr6RShbVkE="),
                "this is some app data",
                "1357747017",
                "k3k4j5"
            )
            .unwrap(),
            "hawk.1.header\n1357747017\nk3k4j5\nGET\n/resource/something?x=1\nexample.com\n443\nU4MKKSmiVxk37JCCrAVIjV/OhB3y+NdwoCr6RShbVkE=\nthis is some app data\n"
        );
        assert_eq!(
            hawk_payload_hash("sha256", b"something to write about", "text/plain; charset=utf-8")
                .unwrap(),
            "2QfCt3GuY9HQnHWyWD3wX68ZOKbynqlfYmuO2ZBRqtY="
        );
        let mut headers = vec![("Content-Type".into(), "application/json".into())];
        let creds = HawkCredentials {
            id: "id-1".into(),
            key: "secret".into(),
            algorithm: "sha256".into(),
            ext: String::new(),
        };
        // No body -> no hash attribute.
        sign_hawk(
            "GET",
            "https://example.com/path?q=1",
            &mut headers,
            None,
            &creds,
            "1700000000",
            "nonce-1",
        )
        .unwrap();
        assert!(!headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .unwrap()
            .1
            .contains("hash="));
        // Non-empty body -> hash included; custom non-ASCII ext preserved.
        let with_ext = HawkCredentials {
            ext: "line1\n\"quoted\" \\ end".into(),
            ..creds.clone()
        };
        let mut headers = vec![("Content-Type".into(), "application/json".into())];
        sign_hawk(
            "POST",
            "https://example.com/path",
            &mut headers,
            Some(b"{}"),
            &with_ext,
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
        assert!(auth.contains(", hash=\""));
        assert!(auth.contains(", ext="));
        assert!(auth.contains(", mac=\""));
        assert!(auth.ends_with('"'));

        // Errors.
        let mut headers = Vec::new();
        let mut bad = creds.clone();
        bad.id.clear();
        assert!(sign_hawk("GET", "https://example.com/", &mut headers, None, &bad, "1", "n").is_err());
        bad.id = "id".into();
        bad.key.clear();
        assert!(sign_hawk("GET", "https://example.com/", &mut headers, None, &bad, "1", "n").is_err());
        bad.key = "key".into();
        bad.algorithm = "md5".into();
        assert!(sign_hawk("GET", "https://example.com/", &mut headers, None, &bad, "1", "n").is_err());
        assert!(hawk_payload_hash("md5", b"", "").is_err());
        assert!(hawk_normalized_string("GET", "not a url", None, "", "1", "n").is_err());
        assert!(hawk_normalized_string("GET", "https://example.com/", None, "", "", "n").is_err());
        assert!(hawk_timestamp_now().parse::<u64>().is_ok());
        assert!(!hawk_nonce().is_empty());
    }
}
