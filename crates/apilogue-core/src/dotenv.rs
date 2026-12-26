//! `.env` import / export helpers (ENV-15).
//!
//! `parse_dotenv` understands `KEY=VALUE`, optional `export ` prefixes,
//! `#` comments, blank lines, single/double quoted values (double quotes
//! support `\n`, `\r`, `\t`, `\"`, `\\`) and inline comments after whitespace.
//! `format_dotenv` renders entries back into a `.env` document that round-trips
//! through the parser.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DotEnvFile {
    pub entries: Vec<(String, String)>,
    /// Human readable notes for lines that were ignored.
    pub skipped: Vec<String>,
}

pub fn parse_dotenv(text: &str) -> DotEnvFile {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut out = DotEnvFile::default();
    for (idx, raw_line) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = if let Some(rest) = line.strip_prefix("export ") {
            rest.trim_start()
        } else {
            line
        };
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            out.skipped
                .push(format!("第 {line_no} 行缺少 \"=\"，已忽略"));
            continue;
        };
        let key = raw_key.trim();
        if key.is_empty() || key.contains(char::is_whitespace) || key.contains('"') || key.contains('\'') {
            out.skipped
                .push(format!("第 {line_no} 行变量名无效（`{key}`），已忽略"));
            continue;
        }
        let value = parse_value(raw_value.trim());
        out.entries.push((key.to_string(), value));
    }
    out
}

fn parse_value(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return rest[..end].to_string();
        }
        return rest.to_string();
    }
    if let Some(rest) = raw.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                    None => out.push('\\'),
                },
                other => out.push(other),
            }
        }
        return out;
    }
    // Unquoted: strip an inline comment that starts after whitespace.
    let mut value = raw;
    let bytes = raw.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] == b'#' && i > 0 && bytes[i - 1].is_ascii_whitespace() {
            value = &raw[..i];
            break;
        }
    }
    value.trim_end().to_string()
}

fn quote_value(value: &str) -> String {
    let needs_quotes = value.chars().any(|c| {
        c.is_whitespace() || matches!(c, '#' | '"' | '\'' | '\\' | '=' | '$')
    });
    if !needs_quotes {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Render entries as a UTF-8 `.env` document (one `KEY=VALUE` per line).
pub fn format_dotenv(entries: &[(String, String)]) -> String {
    let mut out = String::new();
    for (key, value) in entries {
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        out.push_str(key);
        out.push('=');
        out.push_str(&quote_value(value));
        out.push('\n');
    }
    out
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_entries_comments_export_and_blank_lines() {
        let text = "\u{feff}# api env\n\nbase_url=https://api.example.com\n  export token = abc-123  # inline comment\nempty=\n";
        let parsed = parse_dotenv(text);
        assert!(parsed.skipped.is_empty());
        assert_eq!(
            parsed.entries,
            vec![
                ("base_url".to_string(), "https://api.example.com".to_string()),
                ("token".to_string(), "abc-123".to_string()),
                ("empty".to_string(), String::new()),
            ]
        );
    }

    #[test]
    fn parses_single_and_double_quoted_values_and_escapes() {
        let text = "single='hello # not comment'\ndouble=\"line1\\nline2\\t\\\"q\\\" \\\\ end\"\nquoted_comment=\"a # b\" # trailing\n";
        let parsed = parse_dotenv(text);
        assert!(parsed.skipped.is_empty());
        assert_eq!(parsed.entries[0], ("single".into(), "hello # not comment".into()));
        assert_eq!(
            parsed.entries[1],
            ("double".into(), "line1\nline2\t\"q\" \\ end".into())
        );
        assert_eq!(parsed.entries[2], ("quoted_comment".into(), "a # b".into()));
    }

    #[test]
    fn keeps_hash_inside_unquoted_value_without_space() {
        let parsed = parse_dotenv("color=#ff00aa\nnote=value#part\n");
        assert_eq!(parsed.entries[0].1, "#ff00aa");
        assert_eq!(parsed.entries[1].1, "value#part");
    }

    #[test]
    fn reports_malformed_lines_and_bad_keys() {
        let parsed = parse_dotenv("good=1\nno_equals_line\nBAD KEY=2\n=noname\n");
        assert_eq!(parsed.entries, vec![("good".to_string(), "1".to_string())]);
        assert_eq!(parsed.skipped.len(), 3);
        assert!(parsed.skipped[0].contains("第 2 行"));
    }

    #[test]
    fn duplicate_keys_are_preserved_in_order() {
        let parsed = parse_dotenv("a=1\na=2\n");
        assert_eq!(parsed.entries, vec![("a".into(), "1".into()), ("a".into(), "2".into())]);
    }

    #[test]
    fn format_then_parse_roundtrips_values_needing_quotes() {
        let entries = vec![
            ("plain".to_string(), "abc-123".to_string()),
            ("spaces".to_string(), "hello world".to_string()),
            ("hash".to_string(), "a # b".to_string()),
            ("quotes".to_string(), "say \"hi\" and 'bye'".to_string()),
            ("multiline".to_string(), "line1\nline2\tend".to_string()),
            ("empty".to_string(), String::new()),
            ("template".to_string(), "{{base_url}}/v1".to_string()),
        ];
        let text = format_dotenv(&entries);
        let parsed = parse_dotenv(&text);
        assert!(parsed.skipped.is_empty());
        assert_eq!(parsed.entries, entries);
    }

    #[test]
    fn format_skips_empty_keys_and_ends_with_newline() {
        let text = format_dotenv(&[
            ("".into(), "ignored".into()),
            ("A".into(), "1".into()),
            ("B".into(), "2".into()),
        ]);
        assert_eq!(text, "A=1\nB=2\n");
    }
}
