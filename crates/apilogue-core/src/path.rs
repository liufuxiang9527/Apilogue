//! URL path variables (`:id`, `:post_id`, ...) — REQ-04.
//!
//! Placeholders are recognised only in the URL path (before `?` / `#`), at the
//! start of a path segment, so scheme colons (`https:`) and ports
//! (`localhost:8080`) are never treated as variables. Values are percent-
//! encoded as a single path segment when substituted.

use std::collections::BTreeMap;

fn path_end(url: &str) -> usize {
    let bytes = url.as_bytes();
    bytes
        .iter()
        .position(|b| *b == b'?' || *b == b'#')
        .unwrap_or(bytes.len())
}

fn ident_end(bytes: &[u8], start: usize, limit: usize) -> Option<usize> {
    if start >= limit {
        return None;
    }
    let first = bytes[start];
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let mut i = start + 1;
    while i < limit && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    Some(i)
}

/// Extract unique path variable names from `:name` placeholders in `url`, in
/// order of first appearance. Query / fragment placeholders are ignored.
pub fn extract_path_variables(url: &str) -> Vec<String> {
    let bytes = url.as_bytes();
    let end = path_end(url);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < end {
        if bytes[i] == b':' && (i == 0 || bytes[i - 1] == b'/') {
            if let Some(name_end) = ident_end(bytes, i + 1, end) {
                let name = &url[i + 1..name_end];
                if !out.iter().any(|n| n == name) {
                    out.push(name.to_string());
                }
                i = name_end;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Percent-encode a value for insertion as one URL path segment (unreserved
/// ASCII characters `A-Z a-z 0-9 - . _ ~` are kept; everything else is `%XX`).
pub fn encode_path_segment(value: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(value.len());
    for &b in value.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// Substitute `:name` placeholders in the URL path with percent-encoded values.
/// Returns `(new_url, missing_names)`; names without a non-empty value keep
/// their placeholder untouched. Query / fragment portions are not modified.
pub fn substitute_path_variables(
    url: &str,
    values: &BTreeMap<String, String>,
) -> (String, Vec<String>) {
    let bytes = url.as_bytes();
    let end = path_end(url);
    let path = &url[..end];
    let rest = &url[end..];
    let mut out = String::with_capacity(url.len());
    let mut missing: Vec<String> = Vec::new();
    let mut copied = 0usize;
    let mut i = 0usize;
    while i < end {
        if bytes[i] == b':' && (i == 0 || bytes[i - 1] == b'/') {
            if let Some(name_end) = ident_end(bytes, i + 1, end) {
                let name = &path[i + 1..name_end];
                if let Some(value) = values.get(name).filter(|v| !v.is_empty()) {
                    out.push_str(&path[copied..i]);
                    out.push_str(&encode_path_segment(value));
                    copied = name_end;
                } else if !missing.iter().any(|n| n == name) {
                    missing.push(name.to_string());
                }
                i = name_end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&path[copied..]);
    out.push_str(rest);
    (out, missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_path_variables_detects_segment_placeholders() {
        assert_eq!(
            extract_path_variables("https://api.example.com:8443/users/:id/posts/:post_id"),
            vec!["id".to_string(), "post_id".to_string()]
        );
        // Duplicate placeholders are listed once; suffix after the name is kept.
        assert_eq!(
            extract_path_variables("{{base_url}}/users/:id/:id.json/:userId2?next=:ignored"),
            vec!["id".to_string(), "userId2".to_string()]
        );
        // Scheme / port colons and non-identifier colons are ignored.
        assert_eq!(
            extract_path_variables("http://localhost:8080/a/:123/:ok/item:name"),
            vec!["ok".to_string()]
        );
        assert!(extract_path_variables("https://api.example.com/v1/users").is_empty());
    }

    #[test]
    fn encode_path_segment_percent_encodes_utf8_and_delimiters() {
        assert_eq!(encode_path_segment("abc-._~123"), "abc-._~123");
        assert_eq!(encode_path_segment("a b/c?d#e%f"), "a%20b%2Fc%3Fd%23e%25f");
        assert_eq!(
            encode_path_segment("林知夏"),
            "%E6%9E%97%E7%9F%A5%E5%A4%8F"
        );
    }

    #[test]
    fn substitute_path_variables_replaces_path_only_and_reports_missing() {
        let values = BTreeMap::from([
            ("id".to_string(), "林 知/夏".to_string()),
            ("empty".to_string(), String::new()),
        ]);
        let (url, missing) = substitute_path_variables(
            "{{base_url}}/users/:id/posts/:post_id/:id?fallback=:id#frag",
            &values,
        );
        assert_eq!(
            url,
            "{{base_url}}/users/%E6%9E%97%20%E7%9F%A5%2F%E5%A4%8F/posts/:post_id/%E6%9E%97%20%E7%9F%A5%2F%E5%A4%8F?fallback=:id#frag"
        );
        assert_eq!(missing, vec!["post_id".to_string()]);

        let with_empty = BTreeMap::from([("id".to_string(), String::new())]);
        let (url, missing) = substitute_path_variables("/a/:id/b", &with_empty);
        assert_eq!(url, "/a/:id/b");
        assert_eq!(missing, vec!["id".to_string()]);
    }
}
