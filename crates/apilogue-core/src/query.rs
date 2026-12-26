//! Query-string helpers shared by the URL bar and the Params table.
//!
//! `{{variable}}` placeholders inside query keys/values are kept verbatim so
//! template resolution still works after the URL is rebuilt.

use crate::model::KeyValue;

/// Split a URL-ish string into `(base, query, fragment)` without validating it
/// (the URL may still contain `{{placeholders}}`).
pub fn split_url(url: &str) -> (&str, Option<&str>, Option<&str>) {
    let (without_fragment, fragment) = match url.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (url, None),
    };
    let (base, query) = match without_fragment.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (without_fragment, None),
    };
    (base, query, fragment)
}

/// Parse the query string of a URL into ordered, decoded key/value rows.
pub fn parse_query(url: &str) -> Vec<KeyValue> {
    let Some(query) = split_url(url).1 else {
        return Vec::new();
    };
    url::form_urlencoded::parse(query.as_bytes())
        .map(|(name, value)| KeyValue {
            name: name.into_owned(),
            value: value.into_owned(),
            enabled: true,
        })
        .collect()
}

/// Rebuild a URL's query string from ordered params, preserving any fragment
/// and keeping `{{variable}}` placeholders unescaped.
pub fn build_url_with_query(url: &str, params: &[KeyValue]) -> String {
    let (base, _, fragment) = split_url(url);
    let query = params
        .iter()
        .filter(|p| p.enabled && !(p.name.trim().is_empty() && p.value.is_empty()))
        .map(|p| {
            format!(
                "{}={}",
                encode_preserving_templates(&p.name),
                encode_preserving_templates(&p.value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");

    let mut out = String::from(base);
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query);
    }
    if let Some(fragment) = fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn encode_segment(segment: &str) -> String {
    if segment.is_empty() {
        return String::new();
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("", segment);
    let encoded = serializer.finish();
    encoded.strip_prefix('=').unwrap_or(&encoded).to_string()
}

fn encode_preserving_templates(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        let Some(rel_end) = rest[start + 2..].find("}}") else {
            break;
        };
        let end = start + 2 + rel_end + 2;
        out.push_str(&encode_segment(&rest[..start]));
        out.push_str(&rest[start..end]);
        rest = &rest[end..];
    }
    out.push_str(&encode_segment(rest));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_url_handles_query_and_fragment() {
        assert_eq!(split_url("https://x.test/p"), ("https://x.test/p", None, None));
        assert_eq!(
            split_url("https://x.test/p?a=1#frag"),
            ("https://x.test/p", Some("a=1"), Some("frag"))
        );
        assert_eq!(
            split_url("{{base_url}}/v1?a={{id}}#top"),
            ("{{base_url}}/v1", Some("a={{id}}"), Some("top"))
        );
    }

    #[test]
    fn parse_query_decodes_values_and_keeps_duplicates() {
        let params = parse_query("https://x.test/p?a=1&b=hello+world&tag=a&tag=b&zh=%E4%B8%AD%E6%96%87");
        let pairs: Vec<(&str, &str)> = params
            .iter()
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("a", "1"),
                ("b", "hello world"),
                ("tag", "a"),
                ("tag", "b"),
                ("zh", "中文"),
            ]
        );
        assert!(params.iter().all(|p| p.enabled));
        assert!(parse_query("https://x.test/p").is_empty());
    }

    #[test]
    fn build_url_with_query_roundtrips_and_skips_disabled() {
        let params = vec![
            KeyValue::new("role", "admin"),
            KeyValue::new("q", "林 知夏"),
            KeyValue {
                name: "off".into(),
                value: "1".into(),
                enabled: false,
            },
            KeyValue::new("empty", ""),
        ];
        let url = build_url_with_query("https://x.test/users#top", &params);
        assert!(url.starts_with("https://x.test/users?"), "url={url}");
        assert!(url.ends_with("#top"), "url={url}");
        assert!(!url.contains("off"), "disabled param leaked: {url}");
        let parsed = parse_query(&url);
        let pairs: Vec<(&str, &str)> = parsed
            .iter()
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect();
        assert_eq!(pairs, vec![("role", "admin"), ("q", "林 知夏"), ("empty", "")]);
    }

    #[test]
    fn build_url_keeps_template_placeholders_unencoded() {
        let params = vec![
            KeyValue::new("tenant", "{{tenant_id}}"),
            KeyValue::new("path", "a/b"),
        ];
        let url = build_url_with_query("{{base_url}}/v1/users", &params);
        assert!(url.contains("tenant={{tenant_id}}"), "url={url}");
        assert!(url.contains("path=a%2Fb"), "url={url}");
        let parsed = parse_query(&url);
        assert_eq!(parsed[0].value, "{{tenant_id}}");
        assert_eq!(parsed[1].value, "a/b");
    }

    #[test]
    fn build_url_without_params_removes_question_mark() {
        let params = vec![KeyValue {
            name: "a".into(),
            value: "1".into(),
            enabled: false,
        }];
        assert_eq!(
            build_url_with_query("https://x.test/p?a=1", &params),
            "https://x.test/p"
        );
    }
}
