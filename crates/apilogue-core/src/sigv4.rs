//! REQ-13: AWS Signature Version 4 request signing for the `AWS SigV4` auth kind.
//!
//! Pure and timestamp-injectable so tests can use the official AWS examples.

use ring::hmac;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AwsSigV4Config {
    pub access_key: String,
    pub secret_key: String,
    pub session_token: String,
    pub region: String,
    pub service: String,
}

/// Current UTC timestamp in AWS `YYYYMMDDTHHMMSSZ` format.
pub fn aws_sigv4_timestamp_now() -> String {
    let now = time::OffsetDateTime::now_utc();
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    )
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex_lower(&hasher.finalize())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    hmac::sign(&key, data).as_ref().to_vec()
}

fn normalize_header_value(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn aws_uri_encode(input: &[u8], encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for &byte in input {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved || (!encode_slash && byte == b'/') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Preserve already percent-encoded path bytes while encoding anything else.
fn canonical_uri(path: &str) -> String {
    if path.is_empty() {
        return "/".into();
    }
    let bytes = path.as_bytes();
    let mut out = String::with_capacity(path.len());
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            out.push('%');
            out.push((bytes[i + 1] as char).to_ascii_uppercase());
            out.push((bytes[i + 2] as char).to_ascii_uppercase());
            i += 3;
            continue;
        }
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/');
        if unreserved {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
        i += 1;
    }
    out
}

fn canonical_query(url: &url::Url) -> String {
    let mut pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(key, value)| {
            (
                aws_uri_encode(key.as_bytes(), true),
                aws_uri_encode(value.as_bytes(), true),
            )
        })
        .collect();
    pairs.sort();
    pairs
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn set_header(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    headers.retain(|(existing, _)| !existing.eq_ignore_ascii_case(name));
    headers.push((name.to_string(), value));
}

fn validate_timestamp(timestamp: &str) -> Result<(), String> {
    let bytes = timestamp.as_bytes();
    let shape_ok = bytes.len() == 16
        && bytes[8] == b'T'
        && bytes[15] == b'Z'
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[9..15].iter().all(u8::is_ascii_digit);
    if !shape_ok {
        return Err(format!(
            "AWS SigV4 时间戳格式无效：`{timestamp}`（应为 YYYYMMDDTHHMMSSZ）"
        ));
    }
    Ok(())
}

/// Sign `headers` in place with AWS Signature Version 4. Adds `X-Amz-Date`,
/// `Authorization` and (when present) `X-Amz-Security-Token`; S3 requests also
/// carry `X-Amz-Content-Sha256`.
pub fn sign_aws_sigv4(
    method: &str,
    url: &str,
    headers: &mut Vec<(String, String)>,
    payload: &[u8],
    config: &AwsSigV4Config,
    timestamp: &str,
) -> Result<(), String> {
    validate_timestamp(timestamp)?;
    let access_key = config.access_key.trim();
    let secret_key = config.secret_key.trim();
    let region = config.region.trim();
    let service = config.service.trim();
    if access_key.is_empty() {
        return Err("AWS SigV4 Access Key ID 为空".into());
    }
    if secret_key.is_empty() {
        return Err("AWS SigV4 Secret Access Key 为空".into());
    }
    if region.is_empty() {
        return Err("AWS SigV4 Region 为空".into());
    }
    if service.is_empty() {
        return Err("AWS SigV4 Service 为空".into());
    }
    let parsed = url::Url::parse(url).map_err(|err| format!("AWS SigV4 无法解析 URL：{err}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "AWS SigV4 签名 URL 缺少主机名".to_string())?;
    let mut host_header = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    if let Some(port) = parsed.port() {
        host_header = format!("{host_header}:{port}");
    }
    let payload_hash = sha256_hex(payload);
    let method_upper = method.trim().to_ascii_uppercase();
    let date = &timestamp[..8];

    // Replace any stale AWS signing headers.
    headers.retain(|(name, _)| {
        !name.eq_ignore_ascii_case("authorization")
            && !name.eq_ignore_ascii_case("x-amz-date")
            && !name.eq_ignore_ascii_case("x-amz-security-token")
            && !name.eq_ignore_ascii_case("x-amz-content-sha256")
    });
    headers.push(("X-Amz-Date".into(), timestamp.to_string()));
    let session_token = config.session_token.trim();
    if !session_token.is_empty() {
        headers.push(("X-Amz-Security-Token".into(), session_token.to_string()));
    }
    if service == "s3" {
        headers.push(("X-Amz-Content-Sha256".into(), payload_hash.clone()));
    }

    let mut canonical_headers_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    canonical_headers_map
        .entry("host".into())
        .or_default()
        .push(host_header);
    for (name, value) in headers.iter() {
        let lower = name.trim().to_ascii_lowercase();
        if lower == "content-type" || lower.starts_with("x-amz-") {
            canonical_headers_map
                .entry(lower)
                .or_default()
                .push(normalize_header_value(value));
        }
    }
    let signed_headers = canonical_headers_map
        .keys()
        .cloned()
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers = canonical_headers_map
        .iter()
        .map(|(name, values)| format!("{name}:{}\n", values.join(",")))
        .collect::<String>();
    let canonical_request = format!(
        "{method_upper}\n{}\n{}\n{canonical_headers}\n{signed_headers}\n{payload_hash}",
        canonical_uri(parsed.path()),
        canonical_query(&parsed),
    );
    let canonical_hash = sha256_hex(canonical_request.as_bytes());
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{timestamp}\n{scope}\n{canonical_hash}");
    let k_date = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );
    set_header(headers, "Authorization", authorization);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aws_sigv4_matches_official_iam_example() {
        let config = AwsSigV4Config {
            access_key: "AKIDEXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            session_token: String::new(),
            region: "us-east-1".into(),
            service: "iam".into(),
        };
        let mut headers = vec![(
            "Content-Type".to_string(),
            "application/x-www-form-urlencoded; charset=utf-8".to_string(),
        )];
        sign_aws_sigv4(
            "GET",
            "https://iam.amazonaws.com/?Action=ListUsers&Version=2010-05-08",
            &mut headers,
            b"",
            &config,
            "20150830T123600Z",
        )
        .unwrap();
        let auth = headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .map(|(_, value)| value.as_str())
            .unwrap();
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/iam/aws4_request, SignedHeaders=content-type;host;x-amz-date, Signature=5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7"
        );
        assert!(headers
            .iter()
            .any(|(name, value)| name == "X-Amz-Date" && value == "20150830T123600Z"));
    }

    #[test]
    fn aws_sigv4_signs_s3_payloads_session_tokens_and_query_pairs() {
        let config = AwsSigV4Config {
            access_key: "AKIDEXAMPLE".into(),
            secret_key: "secret".into(),
            session_token: "session-token".into(),
            region: "us-west-2".into(),
            service: "s3".into(),
        };
        let mut headers = vec![("Content-Type".into(), "application/json".into())];
        sign_aws_sigv4(
            "put",
            "https://bucket.s3.amazonaws.com/a%20b?b=2&a=hello%20world&a=1",
            &mut headers,
            b"{\"ok\":true}",
            &config,
            "20260101T010203Z",
        )
        .unwrap();
        assert!(headers
            .iter()
            .any(|(name, _)| name == "X-Amz-Security-Token"));
        assert!(headers
            .iter()
            .any(|(name, value)| name == "X-Amz-Content-Sha256" && value.len() == 64));
        let auth = headers
            .iter()
            .find(|(name, _)| name == "Authorization")
            .unwrap()
            .1
            .clone();
        assert!(auth.contains("Credential=AKIDEXAMPLE/20260101/us-west-2/s3/aws4_request"));
        assert!(auth.contains("SignedHeaders=content-type;host;x-amz-content-sha256;x-amz-date;x-amz-security-token"));
        assert!(auth.contains(", Signature="));
        // Query pairs are sorted and canonicalized.
        let parsed = url::Url::parse("https://x.test/?b=2&a=hello%20world&a=1").unwrap();
        assert_eq!(
            canonical_query(&parsed),
            "a=1&a=hello%20world&b=2"
        );
        assert_eq!(canonical_uri("/a%20b/c d"), "/a%20b/c%20d");
    }

    #[test]
    fn aws_sigv4_rejects_invalid_timestamp_and_missing_fields() {
        let config = AwsSigV4Config {
            access_key: "AK".into(),
            secret_key: "SK".into(),
            session_token: String::new(),
            region: "us-east-1".into(),
            service: "execute-api".into(),
        };
        let mut headers = Vec::new();
        assert!(sign_aws_sigv4(
            "GET",
            "https://example.com/",
            &mut headers,
            b"",
            &config,
            "2015-08-30T12:36:00Z"
        )
        .is_err());
        let mut empty = config.clone();
        empty.secret_key.clear();
        assert!(sign_aws_sigv4(
            "GET",
            "https://example.com/",
            &mut headers,
            b"",
            &empty,
            "20260101T000000Z"
        )
        .is_err());
        assert!(aws_sigv4_timestamp_now().len() == 16);
    }
}
