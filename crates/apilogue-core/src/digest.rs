//! REQ-13: HTTP Digest Access Authentication (RFC 7616 / RFC 2069 legacy).
//!
//! Pure challenge parser + response builder used by the blocking HTTP
//! transport to retry a `401 WWW-Authenticate: Digest` challenge.

use md5::Digest as _;
use ring::rand::{SecureRandom, SystemRandom};
use sha2::Sha256;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigestCredentials {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigestAlgorithm {
    Md5,
    Md5Sess,
    Sha256,
    Sha256Sess,
}

impl DigestAlgorithm {
    pub fn label(self) -> &'static str {
        match self {
            DigestAlgorithm::Md5 => "MD5",
            DigestAlgorithm::Md5Sess => "MD5-sess",
            DigestAlgorithm::Sha256 => "SHA-256",
            DigestAlgorithm::Sha256Sess => "SHA-256-sess",
        }
    }

    pub fn is_sess(self) -> bool {
        matches!(self, DigestAlgorithm::Md5Sess | DigestAlgorithm::Sha256Sess)
    }

    fn uses_sha256(self) -> bool {
        matches!(self, DigestAlgorithm::Sha256 | DigestAlgorithm::Sha256Sess)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub algorithm: DigestAlgorithm,
    /// Lowercased qop tokens (`auth`, `auth-int`); empty for RFC 2069.
    pub qop: Vec<String>,
    pub stale: bool,
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn hash(algorithm: DigestAlgorithm, data: &[u8]) -> String {
    if algorithm.uses_sha256() {
        hex(&Sha256::digest(data))
    } else {
        hex(&md5::Md5::digest(data))
    }
}

fn escape_quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn starts_with_digest(header: &str) -> Option<&str> {
    let trimmed = header.trim_start();
    let len = "digest".len();
    if trimmed.len() >= len && trimmed[..len].eq_ignore_ascii_case("digest") {
        let rest = &trimmed[len..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Some(rest.trim_start());
        }
    }
    None
}

/// Parse a single `WWW-Authenticate: Digest ...` challenge header.
pub fn parse_digest_challenge(header: &str) -> Result<DigestChallenge, String> {
    let rest = starts_with_digest(header)
        .ok_or_else(|| "不是 Digest 认证质询（缺少 Digest scheme）".to_string())?;
    let bytes = rest.as_bytes();
    let mut params: BTreeMap<String, String> = BTreeMap::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b',' || bytes[i].is_ascii_whitespace()) {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' && bytes[i] != b',' && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = rest[key_start..i].trim().to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            // Unknown token without value: skip to next comma.
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let mut out = String::new();
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    out.push(bytes[i + 1] as char);
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                out.push(bytes[i] as char);
                i += 1;
            }
            out
        } else {
            let value_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            rest[value_start..i].trim().to_string()
        };
        if !key.is_empty() {
            params.insert(key, value);
        }
    }
    let realm = params
        .get("realm")
        .cloned()
        .ok_or_else(|| "Digest 质询缺少 realm".to_string())?;
    let nonce = params
        .get("nonce")
        .cloned()
        .filter(|nonce| !nonce.is_empty())
        .ok_or_else(|| "Digest 质询缺少 nonce".to_string())?;
    let algorithm = match params
        .get("algorithm")
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("") | Some("md5") => DigestAlgorithm::Md5,
        Some("md5-sess") => DigestAlgorithm::Md5Sess,
        Some("sha-256") => DigestAlgorithm::Sha256,
        Some("sha-256-sess") => DigestAlgorithm::Sha256Sess,
        Some(other) => {
            return Err(format!(
                "不支持的 Digest algorithm `{other}`（支持 MD5 / MD5-sess / SHA-256 / SHA-256-sess）"
            ));
        }
    };
    let qop = params
        .get("qop")
        .map(|raw| {
            raw.split(',')
                .map(|token| token.trim().to_ascii_lowercase())
                .filter(|token| !token.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let stale = params
        .get("stale")
        .map(|value| value.trim().eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    Ok(DigestChallenge {
        realm,
        nonce,
        opaque: params.get("opaque").cloned(),
        algorithm,
        qop,
        stale,
    })
}

pub fn digest_cnonce() -> String {
    let mut bytes = [0u8; 16];
    if SystemRandom::new().fill(&mut bytes).is_ok() {
        return hex(&bytes);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:032x}")
}

/// Request target used in `uri=` and `HA2`: path plus `?query` (no scheme/host).
pub fn digest_uri(url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(url).map_err(|err| format!("Digest 无法解析 URL：{err}"))?;
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    Ok(match parsed.query() {
        Some(query) if !query.is_empty() => format!("{path}?{query}"),
        _ => path.to_string(),
    })
}

/// Build the `Authorization: Digest ...` header value for one attempt.
/// `nc` is the 1-based nonce count (formatted as 8 lowercase hex digits).
pub fn build_digest_authorization(
    method: &str,
    url: &str,
    body: &[u8],
    challenge: &DigestChallenge,
    credentials: &DigestCredentials,
    cnonce: &str,
    nc: u32,
) -> Result<String, String> {
    let username = credentials.username.trim();
    if username.is_empty() {
        return Err("Digest 用户名不能为空".into());
    }
    let uri = digest_uri(url)?;
    let method_upper = method.trim().to_ascii_uppercase();
    let algorithm = challenge.algorithm;
    let mut ha1 = hash(
        algorithm,
        format!("{username}:{}:{}", challenge.realm, credentials.password).as_bytes(),
    );
    if algorithm.is_sess() {
        ha1 = hash(
            algorithm,
            format!("{ha1}:{}:{cnonce}", challenge.nonce).as_bytes(),
        );
    }
    let qop = if challenge.qop.iter().any(|token| token == "auth") {
        Some("auth")
    } else if challenge.qop.iter().any(|token| token == "auth-int") {
        Some("auth-int")
    } else {
        None
    };
    let ha2 = match qop {
        Some("auth-int") => hash(
            algorithm,
            format!("{method_upper}:{uri}:{}", hash(algorithm, body)).as_bytes(),
        ),
        _ => hash(algorithm, format!("{method_upper}:{uri}").as_bytes()),
    };
    let response = match qop {
        Some(qop) => {
            let nc_value = format!("{nc:08x}");
            hash(
                algorithm,
                format!(
                    "{ha1}:{}:{nc_value}:{cnonce}:{qop}:{ha2}",
                    challenge.nonce
                )
                .as_bytes(),
            )
        }
        None => hash(
            algorithm,
            format!("{ha1}:{}:{ha2}", challenge.nonce).as_bytes(),
        ),
    };
    let mut parts = vec![
        format!("username=\"{}\"", escape_quoted(username)),
        format!("realm=\"{}\"", escape_quoted(&challenge.realm)),
        format!("nonce=\"{}\"", escape_quoted(&challenge.nonce)),
        format!("uri=\"{}\"", escape_quoted(&uri)),
        format!("response=\"{response}\""),
        format!("algorithm={}", algorithm.label()),
    ];
    if let Some(qop) = qop {
        parts.push(format!("qop={qop}"));
        parts.push(format!("nc={nc:08x}"));
        parts.push(format!("cnonce=\"{}\"", escape_quoted(cnonce)));
    }
    if let Some(opaque) = challenge.opaque.as_deref().filter(|value| !value.is_empty()) {
        parts.push(format!("opaque=\"{}\"", escape_quoted(opaque)));
    }
    Ok(format!("Digest {}", parts.join(", ")))
}

/// RFC 7616 §3.9.1 MD5 example (`Mufasa` / `Circle of Life`) — used by tests.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_matches_rfc7616_md5_reference_example() {
        let challenge = parse_digest_challenge(
            "Digest realm=\"http-auth@example.org\", qop=\"auth, auth-int\", algorithm=MD5, nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\"",
        )
        .unwrap();
        assert_eq!(challenge.realm, "http-auth@example.org");
        assert_eq!(challenge.algorithm, DigestAlgorithm::Md5);
        assert_eq!(challenge.qop, vec!["auth", "auth-int"]);
        assert!(!challenge.stale);
        assert_eq!(challenge.opaque.as_deref(), Some("FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS"));
        let creds = DigestCredentials {
            username: "Mufasa".into(),
            password: "Circle of Life".into(),
        };
        let header = build_digest_authorization(
            "GET",
            "http://www.example.org/dir/index.html",
            b"",
            &challenge,
            &creds,
            "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ",
            1,
        )
        .unwrap();
        assert!(
            header.contains("response=\"8ca523f5e9506fed4657c9700eebdbec\""),
            "unexpected digest header: {header}"
        );
        assert!(header.starts_with("Digest username=\"Mufasa\", realm=\"http-auth@example.org\", nonce=\"7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v\", uri=\"/dir/index.html\", response=\"8ca523f5e9506fed4657c9700eebdbec\", algorithm=MD5, qop=auth, nc=00000001, cnonce=\"f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ\", opaque=\"FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS\""));
    }

    #[test]
    fn digest_parses_algorithms_sess_auth_int_stale_and_rejects_bad_input() {
        let sha = parse_digest_challenge(
            "Digest realm=\"r\", nonce=\"n\", algorithm=SHA-256-sess, qop=\"auth-int\", stale=TRUE",
        )
        .unwrap();
        assert_eq!(sha.algorithm, DigestAlgorithm::Sha256Sess);
        assert_eq!(sha.qop, vec!["auth-int"]);
        assert!(sha.stale);
        let creds = DigestCredentials {
            username: "alice".into(),
            password: "s3cret".into(),
        };
        let header = build_digest_authorization(
            "POST",
            "https://example.com/path?a=1&b=2",
            b"{\"x\":1}",
            &sha,
            &creds,
            "cnonce-1",
            2,
        )
        .unwrap();
        assert!(header.contains("algorithm=SHA-256-sess"));
        assert!(header.contains("qop=auth-int"));
        assert!(header.contains("nc=00000002"));
        assert!(header.contains("uri=\"/path?a=1&b=2\""));
        // Different body changes auth-int response.
        let other = build_digest_authorization(
            "POST",
            "https://example.com/path?a=1&b=2",
            b"{\"x\":2}",
            &sha,
            &creds,
            "cnonce-1",
            2,
        )
        .unwrap();
        assert_ne!(header, other);

        // Legacy RFC 2069 challenge without qop.
        let legacy = parse_digest_challenge("Digest realm=\"legacy\", nonce=\"n1\"").unwrap();
        assert_eq!(legacy.algorithm, DigestAlgorithm::Md5);
        assert!(legacy.qop.is_empty());
        let legacy_header = build_digest_authorization(
            "GET",
            "http://example.com/",
            b"",
            &legacy,
            &creds,
            "ignored",
            1,
        )
        .unwrap();
        assert!(!legacy_header.contains("qop="));
        assert!(!legacy_header.contains("cnonce="));

        assert!(parse_digest_challenge("Basic realm=\"x\"").is_err());
        assert!(parse_digest_challenge("Digest realm=\"x\"").is_err());
        assert!(parse_digest_challenge("Digest realm=\"x\", nonce=\"n\", algorithm=SHA-512").is_err());
        assert!(digest_uri("http://example.com").unwrap() == "/");
        assert!(digest_cnonce().len() == 32);
        let mut empty = creds.clone();
        empty.username.clear();
        assert!(build_digest_authorization("GET", "http://example.com/", b"", &legacy, &empty, "c", 1).is_err());
    }
}
