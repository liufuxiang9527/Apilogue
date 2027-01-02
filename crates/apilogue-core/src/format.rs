//! Request body formatting helpers (REQ-27 / REQ-07): pretty-print and minify
//! JSON (preserving key order and original token lexemes) and pretty-print XML
//! with line / column syntax diagnostics.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormatError {
    /// `"JSON"` | `"XML"` | `"Body"`.
    pub kind: &'static str,
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} 语法错误：第 {} 行第 {} 列（{}）",
            self.kind, self.line, self.column, self.message
        )
    }
}

fn next_non_ws(chars: &[char], mut index: usize) -> Option<char> {
    while index < chars.len() {
        if !chars[index].is_whitespace() {
            return Some(chars[index]);
        }
        index += 1;
    }
    None
}

fn prev_non_ws(chars: &[char], index: usize) -> Option<char> {
    let mut index = index;
    while index > 0 {
        index -= 1;
        if !chars[index].is_whitespace() {
            return Some(chars[index]);
        }
    }
    None
}

fn validate_json(text: &str) -> Result<(), FormatError> {
    serde_json::from_str::<serde_json::Value>(text).map(|_| ()).map_err(|err| {
        let raw = err.to_string();
        let detail = raw
            .split(" at line ")
            .next()
            .unwrap_or(raw.as_str())
            .trim()
            .to_string();
        FormatError {
            kind: "JSON",
            message: detail,
            line: err.line().max(1),
            column: err.column().max(1),
        }
    })
}

fn pretty_json(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len() + 32);
    let mut indent = 0usize;
    let mut i = 0usize;
    while i < len {
        let ch = chars[i];
        match ch {
            c if c.is_whitespace() => {
                i += 1;
            }
            '"' => {
                let start = i;
                i += 1;
                while i < len {
                    if chars[i] == '\\' {
                        i += 2;
                    } else if chars[i] == '"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                let end = i.min(len);
                out.extend(&chars[start..end]);
                i = end;
            }
            '{' | '[' => {
                out.push(ch);
                let next = next_non_ws(&chars, i + 1);
                let matching_close = if ch == '{' { '}' } else { ']' };
                if next != Some(matching_close) {
                    indent += 1;
                    out.push('\n');
                    for _ in 0..indent {
                        out.push_str("  ");
                    }
                }
                i += 1;
            }
            '}' | ']' => {
                let matching_open = if ch == '}' { '{' } else { '[' };
                let is_empty = prev_non_ws(&chars, i) == Some(matching_open);
                if !is_empty {
                    indent = indent.saturating_sub(1);
                    out.push('\n');
                    for _ in 0..indent {
                        out.push_str("  ");
                    }
                }
                out.push(ch);
                i += 1;
            }
            ',' => {
                out.push(',');
                out.push('\n');
                for _ in 0..indent {
                    out.push_str("  ");
                }
                i += 1;
            }
            ':' => {
                out.push(':');
                out.push(' ');
                i += 1;
            }
            _ => {
                let start = i;
                while i < len
                    && !chars[i].is_whitespace()
                    && !matches!(chars[i], ',' | '}' | ']' | ':' | '{' | '[')
                {
                    i += 1;
                }
                if i == start {
                    out.push(ch);
                    i += 1;
                } else {
                    out.extend(&chars[start..i]);
                }
            }
        }
    }
    out
}

fn compact_json(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < len {
        match chars[i] {
            '"' => {
                let start = i;
                i += 1;
                while i < len {
                    if chars[i] == '\\' {
                        i += 2;
                    } else if chars[i] == '"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                let end = i.min(len);
                out.extend(&chars[start..end]);
                i = end;
            }
            c if c.is_whitespace() => i += 1,
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Pretty-print JSON with 2-space indentation while preserving key order,
/// string escapes and number lexemes.
pub fn format_json(text: &str) -> Result<String, FormatError> {
    validate_json(text)?;
    Ok(pretty_json(text))
}

/// Minify JSON (remove whitespace outside strings) after validating syntax.
pub fn minify_json(text: &str) -> Result<String, FormatError> {
    validate_json(text)?;
    Ok(compact_json(text))
}

fn starts_with_chars(chars: &[char], index: usize, needle: &str) -> bool {
    let needle_chars: Vec<char> = needle.chars().collect();
    if index + needle_chars.len() > chars.len() {
        return false;
    }
    chars[index..index + needle_chars.len()] == needle_chars[..]
}

fn find_sequence(chars: &[char], start: usize, needle: &str) -> Option<usize> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() || start >= chars.len() {
        return None;
    }
    let mut i = start;
    while i + needle_chars.len() <= chars.len() {
        if chars[i..i + needle_chars.len()] == needle_chars[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn position_at(chars: &[char], index: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut column = 1usize;
    for ch in chars.iter().take(index.min(chars.len())) {
        if *ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn xml_error(chars: &[char], index: usize, message: impl Into<String>) -> FormatError {
    let (line, column) = position_at(chars, index);
    FormatError {
        kind: "XML",
        message: message.into(),
        line,
        column,
    }
}

#[derive(Clone, Debug)]
enum XmlToken {
    Open {
        name: String,
        raw: String,
        self_closing: bool,
    },
    Close {
        name: String,
        raw: String,
    },
    Text {
        text: String,
    },
    Raw {
        raw: String,
    },
}

/// Collapse whitespace outside quoted attribute values inside a tag.
fn normalize_xml_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut out = String::with_capacity(trimmed.len());
    let mut quote: Option<char> = None;
    let mut pending_space = false;
    for ch in trimmed.chars() {
        if let Some(q) = quote {
            out.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            if pending_space && !out.ends_with('<') && !out.ends_with(' ') {
                out.push(' ');
            }
            pending_space = false;
            quote = Some(ch);
            out.push(ch);
        } else if ch.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space {
                if ch != '>' && ch != '/' && !out.ends_with('<') && !out.ends_with(' ') {
                    out.push(' ');
                }
                pending_space = false;
            }
            out.push(ch);
        }
    }
    out
}

fn find_raw_element_close(chars: &[char], start: usize, name: &str) -> Option<usize> {
    let lowered_name: Vec<char> = name.to_ascii_lowercase().chars().collect();
    let mut i = start;
    while i + 2 + lowered_name.len() < chars.len() {
        if chars[i] == '<' && chars[i + 1] == '/' {
            let mut matched = true;
            for (offset, expected) in lowered_name.iter().enumerate() {
                if chars[i + 2 + offset].to_ascii_lowercase() != *expected {
                    matched = false;
                    break;
                }
            }
            if matched {
                let after = i + 2 + lowered_name.len();
                if chars
                    .get(after)
                    .is_some_and(|c| c.is_whitespace() || *c == '>')
                {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn html_void_element(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn html_block_closes_p(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "details"
            | "dialog"
            | "div"
            | "dl"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "search"
            | "section"
            | "table"
            | "ul"
    )
}

fn html_auto_close(open: &str, new: &str) -> bool {
    let open = open.to_ascii_lowercase();
    let new = new.to_ascii_lowercase();
    match open.as_str() {
        "li" => new == "li",
        "dt" | "dd" => matches!(new.as_str(), "dt" | "dd"),
        "p" => html_block_closes_p(&new),
        "rt" | "rp" => matches!(new.as_str(), "rt" | "rp"),
        "optgroup" => new == "optgroup",
        "option" => matches!(new.as_str(), "option" | "optgroup"),
        "thead" | "tbody" | "tfoot" => matches!(new.as_str(), "thead" | "tbody" | "tfoot"),
        "tr" => matches!(new.as_str(), "tr" | "thead" | "tbody" | "tfoot"),
        "td" | "th" => matches!(
            new.as_str(),
            "td" | "th" | "tr" | "thead" | "tbody" | "tfoot"
        ),
        "colgroup" => new == "colgroup",
        "head" => new == "body",
        _ => false,
    }
}

fn xml_tokens(chars: &[char], html: bool) -> Result<Vec<XmlToken>, FormatError> {
    let len = chars.len();
    let mut i = 0usize;
    let mut tokens: Vec<XmlToken> = Vec::new();
    let mut stack: Vec<(String, usize)> = Vec::new();
    let mut saw_tag = false;

    while i < len {
        if chars[i] != '<' {
            let start = i;
            while i < len && chars[i] != '<' {
                i += 1;
            }
            let raw: String = chars[start..i].iter().collect();
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                tokens.push(XmlToken::Text {
                    text: trimmed.to_string(),
                });
            }
            continue;
        }
        let start = i;
        if starts_with_chars(chars, start, "<!--") {
            let Some(end) = find_sequence(chars, start + 4, "-->") else {
                return Err(xml_error(chars, start, "注释未闭合（缺少 `-->`）"));
            };
            saw_tag = true;
            tokens.push(XmlToken::Raw {
                raw: chars[start..end + 3].iter().collect(),
            });
            i = end + 3;
            continue;
        }
        if starts_with_chars(chars, start, "<?") {
            let Some(end) = find_sequence(chars, start + 2, "?>") else {
                return Err(xml_error(chars, start, "处理指令未闭合（缺少 `?>`）"));
            };
            saw_tag = true;
            tokens.push(XmlToken::Raw {
                raw: chars[start..end + 2].iter().collect(),
            });
            i = end + 2;
            continue;
        }
        if starts_with_chars(chars, start, "<![CDATA[") {
            let Some(end) = find_sequence(chars, start + 9, "]]>") else {
                return Err(xml_error(chars, start, "CDATA 未闭合（缺少 `]]>`）"));
            };
            saw_tag = true;
            tokens.push(XmlToken::Raw {
                raw: chars[start..end + 3].iter().collect(),
            });
            i = end + 3;
            continue;
        }
        if starts_with_chars(chars, start, "<!") {
            let mut j = start + 2;
            let mut quote: Option<char> = None;
            let mut bracket_depth = 0usize;
            let mut end: Option<usize> = None;
            while j < len {
                let c = chars[j];
                if let Some(q) = quote {
                    if c == q {
                        quote = None;
                    }
                } else if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c == '[' {
                    bracket_depth += 1;
                } else if c == ']' {
                    bracket_depth = bracket_depth.saturating_sub(1);
                } else if c == '>' && bracket_depth == 0 {
                    end = Some(j);
                    break;
                }
                j += 1;
            }
            let Some(end) = end else {
                return Err(xml_error(chars, start, "声明未闭合（缺少 `>`）"));
            };
            saw_tag = true;
            tokens.push(XmlToken::Raw {
                raw: chars[start..=end].iter().collect(),
            });
            i = end + 1;
            continue;
        }
        if starts_with_chars(chars, start, "</") {
            let Some(rel_end) = chars[start + 2..].iter().position(|c| *c == '>') else {
                return Err(xml_error(chars, start, "闭合标签未闭合（缺少 `>`）"));
            };
            let end = start + 2 + rel_end;
            let name: String = chars[start + 2..end].iter().collect();
            let name = name.trim().to_string();
            if name.is_empty() {
                return Err(xml_error(chars, start, "闭合标签缺少名称"));
            }
            saw_tag = true;
            if html {
                if let Some(pos) = stack
                    .iter()
                    .rposition(|(open, _)| open.eq_ignore_ascii_case(&name))
                {
                    while stack.len() > pos + 1 {
                        let (closed, _) = stack.pop().unwrap();
                        tokens.push(XmlToken::Close {
                            raw: format!("</{closed}>"),
                            name: closed,
                        });
                    }
                    let (open_name, _) = stack.pop().unwrap();
                    tokens.push(XmlToken::Close {
                        name: open_name,
                        raw: format!("</{name}>"),
                    });
                } else {
                    tokens.push(XmlToken::Raw {
                        raw: format!("</{name}>"),
                    });
                }
                i = end + 1;
                continue;
            }
            let Some((open_name, _)) = stack.pop() else {
                return Err(xml_error(
                    chars,
                    start,
                    format!("多余的闭合标签 `</{name}>`"),
                ));
            };
            if open_name != name {
                return Err(xml_error(
                    chars,
                    start,
                    format!("标签 `<{open_name}>` 与闭合标签 `</{name}>` 不匹配"),
                ));
            }
            tokens.push(XmlToken::Close {
                name,
                raw: format!("</{}>", open_name),
            });
            i = end + 1;
            continue;
        }
        // Opening tag: scan to the first `>` outside quoted attribute values.
        let mut j = start + 1;
        let mut quote: Option<char> = None;
        let mut end: Option<usize> = None;
        while j < len {
            let c = chars[j];
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '>' {
                end = Some(j);
                break;
            }
            j += 1;
        }
        let Some(end) = end else {
            return Err(xml_error(chars, start, "标签未闭合（缺少 `>`）"));
        };
        let raw_slice: String = chars[start..=end].iter().collect();
        let normalized = normalize_xml_tag(&raw_slice);
        let mut self_closing = normalized
            .trim_end_matches('>')
            .trim_end()
            .ends_with('/');
        let name_end = chars[start + 1..end]
            .iter()
            .position(|c| c.is_whitespace() || *c == '/' || *c == '>')
            .map(|offset| start + 1 + offset)
            .unwrap_or(end);
        let name: String = chars[start + 1..name_end].iter().collect();
        if name.is_empty() || name.starts_with('!') || name.starts_with('?') {
            return Err(xml_error(chars, start, "无效的标签名称"));
        }
        saw_tag = true;
        if html {
            while let Some((open_name, _)) = stack.last() {
                if html_auto_close(open_name, &name) {
                    let (closed, _) = stack.pop().unwrap();
                    tokens.push(XmlToken::Close {
                        raw: format!("</{closed}>"),
                        name: closed,
                    });
                } else {
                    break;
                }
            }
            if html_void_element(&name) {
                self_closing = true;
            }
        }
        if !self_closing {
            stack.push((name.clone(), start));
        }
        let is_raw_text = name.eq_ignore_ascii_case("script")
            || name.eq_ignore_ascii_case("style");
        let tag_name = name.clone();
        tokens.push(XmlToken::Open {
            name,
            raw: normalized,
            self_closing,
        });
        if !self_closing && is_raw_text {
            if let Some(close_pos) = find_raw_element_close(chars, end + 1, &tag_name) {
                let inner: String = chars[end + 1..close_pos].iter().collect();
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    tokens.push(XmlToken::Text {
                        text: trimmed.to_string(),
                    });
                }
                i = close_pos;
                continue;
            }
        }
        i = end + 1;
    }

    if !saw_tag {
        return Err(xml_error(chars, 0, "未找到 XML 标签"));
    }
    if html {
        while let Some((name, _)) = stack.pop() {
            tokens.push(XmlToken::Close {
                raw: format!("</{name}>"),
                name,
            });
        }
    } else if let Some((name, pos)) = stack.last() {
        return Err(xml_error(chars, *pos, format!("标签 `<{name}>` 未闭合")));
    }
    Ok(tokens)
}

fn format_markup(text: &str, html: bool) -> Result<String, FormatError> {
    let chars: Vec<char> = text.chars().collect();
    if chars.iter().all(|c| c.is_whitespace()) {
        let mut err = xml_error(&chars, 0, if html { "HTML 内容为空" } else { "XML 内容为空" });
        if html {
            err.kind = "HTML";
        }
        return Err(err);
    }
    let tokens = xml_tokens(&chars, html).map_err(|mut err| {
        if html {
            err.kind = "HTML";
        }
        err
    })?;
    let mut lines: Vec<String> = Vec::new();
    let mut depth = 0usize;
    let indent = |level: usize| "  ".repeat(level);
    let mut i = 0usize;
    while i < tokens.len() {
        match &tokens[i] {
            XmlToken::Open {
                name,
                raw,
                self_closing,
            } => {
                if !*self_closing {
                    if let Some(XmlToken::Close {
                        name: close_name,
                        raw: close_raw,
                    }) = tokens.get(i + 1)
                    {
                        if close_name == name {
                            lines.push(format!("{}{}{}", indent(depth), raw, close_raw));
                            i += 2;
                            continue;
                        }
                    }
                    if let Some(XmlToken::Text { text }) = tokens.get(i + 1) {
                        if !text.contains('\n') {
                            if let Some(XmlToken::Close {
                                name: close_name,
                                raw: close_raw,
                            }) = tokens.get(i + 2)
                            {
                                if close_name == name {
                                    lines.push(format!(
                                        "{}{}{}{}",
                                        indent(depth),
                                        raw,
                                        text,
                                        close_raw
                                    ));
                                    i += 3;
                                    continue;
                                }
                            }
                        }
                    }
                }
                lines.push(format!("{}{}", indent(depth), raw));
                if !*self_closing {
                    depth += 1;
                }
            }
            XmlToken::Close { raw, .. } => {
                depth = depth.saturating_sub(1);
                lines.push(format!("{}{}", indent(depth), raw));
            }
            XmlToken::Text { text } => {
                for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
                    lines.push(format!("{}{}", indent(depth), line));
                }
            }
            XmlToken::Raw { raw } => {
                lines.push(format!("{}{}", indent(depth), raw.trim()));
            }
        }
        i += 1;
    }
    Ok(lines.join("\n"))
}

/// Pretty-print well-formed XML with 2-space indentation and report
/// mismatched / unclosed tags with line and column.
pub fn format_xml(text: &str) -> Result<String, FormatError> {
    let formatted = format_markup(text, false)?;
    if !looks_like_html_markup(text.trim_start()) {
        crate::xml::validate_xml_document(text)?;
    }
    Ok(formatted)
}

/// Pretty-print HTML with 2-space indentation. Void elements and optional
/// closing tags (`p`, `li`, `dt/dd`, `option`, table rows / cells, etc.) are
/// normalized with explicit closing tags instead of being rejected.
pub fn format_html(text: &str) -> Result<String, FormatError> {
    format_markup(text, true)
}

fn looks_like_html_markup(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("<!doctype html") {
        return true;
    }
    let Some(after) = lower.strip_prefix('<') else {
        return false;
    };
    let name_end = after
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(after.len());
    let name = &after[..name_end];
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "div"
            | "p"
            | "span"
            | "ul"
            | "ol"
            | "li"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "td"
            | "th"
            | "form"
            | "input"
            | "button"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "main"
            | "script"
            | "style"
            | "meta"
            | "link"
            | "br"
            | "img"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "pre"
            | "blockquote"
    )
}

/// Auto-detect JSON (`{` / `[` first), HTML or XML (`<` first) and format it.
pub fn format_request_body(text: &str) -> Result<(String, &'static str), FormatError> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        Ok((format_json(text)?, "JSON"))
    } else if trimmed.starts_with('<') {
        if looks_like_html_markup(trimmed) {
            Ok((format_html(text)?, "HTML"))
        } else {
            Ok((format_xml(text)?, "XML"))
        }
    } else {
        Err(FormatError {
            kind: "Body",
            message: "仅支持 JSON（以 { 或 [ 开头）或 XML（以 < 开头）格式化".to_string(),
            line: 1,
            column: 1,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_pretty_and_minify_preserve_key_order_and_escapes() {
        let input = "{\"z\":1,\"a\":{\"b\":[1,2],\"empty\":{},\"text\":\"你好\\n\\\"q\\\"\"}}";
        let pretty = format_json(input).expect("valid json");
        assert_eq!(
            pretty,
            "{\n  \"z\": 1,\n  \"a\": {\n    \"b\": [\n      1,\n      2\n    ],\n    \"empty\": {},\n    \"text\": \"你好\\n\\\"q\\\"\"\n  }\n}"
        );
        let compact = minify_json(&pretty).expect("valid json");
        assert_eq!(compact, input);
        assert!(!compact.contains('\n'));
        assert_eq!(format_json("[]").unwrap(), "[]");
        assert_eq!(format_json(" { \"x\" : [ ] } ").unwrap(), "{\n  \"x\": []\n}");
        assert_eq!(minify_json(" { \"x\" : [ ] } ").unwrap(), "{\"x\":[]}");
    }

    #[test]
    fn json_format_errors_report_line_and_column() {
        let err = format_json("{\n  \"a\": 1\n  \"b\": 2\n}").expect_err("missing comma");
        assert_eq!(err.kind, "JSON");
        assert_eq!(err.line, 3);
        assert!(err.column >= 1);
        let display = err.to_string();
        assert!(display.starts_with("JSON 语法错误：第 3 行第 "), "{display}");
        let err = minify_json("{bad}").expect_err("invalid json");
        assert_eq!(err.kind, "JSON");
        assert_eq!(err.line, 1);
        let err = format_request_body("plain text").expect_err("not json/xml");
        assert_eq!(err.kind, "Body");
        assert!(err.to_string().contains("仅支持 JSON"));
    }

    #[test]
    fn xml_format_indents_attributes_and_keeps_inline_text() {
        let input = "<?xml version=\"1.0\"?><!-- note --><root id=\"1\" data-x=\"a > b\"><item name=\"a\">hello</item><empty/><nested><x>1</x></nested></root>";
        let formatted = format_xml(input).expect("valid xml");
        assert_eq!(
            formatted,
            "<?xml version=\"1.0\"?>\n<!-- note -->\n<root id=\"1\" data-x=\"a > b\">\n  <item name=\"a\">hello</item>\n  <empty/>\n  <nested>\n    <x>1</x>\n  </nested>\n</root>"
        );
        let (auto, kind) = format_request_body("  <a><b>1</b></a>").unwrap();
        assert_eq!(kind, "XML");
        assert_eq!(auto, "<a>\n  <b>1</b>\n</a>");
        let multiline_tag = "<root\n   a=\"1\"\n   b=\"2\"><item>text</item></root>";
        assert_eq!(
            format_xml(multiline_tag).unwrap(),
            "<root a=\"1\" b=\"2\">\n  <item>text</item>\n</root>"
        );
        let script = "<html><script>if (a < b) { x(); }</script><body><br/></body></html>";
        assert!(format_xml(script).is_ok());

        let parsed = crate::parse_xml_document(
            r#"<?xml version="1.0"?><root xmlns:ns="urn:test" ns:id="1" plain="a &amp; b"><ns:item>hi &lt;ok&gt; <![CDATA[raw <tag>]]></ns:item><other/></root>"#,
        )
        .expect("namespaced xml");
        assert_eq!(parsed.root.name, "root");
        assert_eq!(parsed.root.namespace, None);
        assert_eq!(parsed.root.attributes.len(), 2);
        let namespaced = parsed
            .root
            .attributes
            .iter()
            .find(|attr| attr.name == "id")
            .unwrap();
        assert_eq!(namespaced.namespace.as_deref(), Some("urn:test"));
        assert_eq!(namespaced.value, "1");
        let plain = parsed
            .root
            .attributes
            .iter()
            .find(|attr| attr.name == "plain")
            .unwrap();
        assert_eq!(plain.value, "a & b");
        assert_eq!(parsed.root.children.len(), 2);
        assert_eq!(parsed.root.children[0].name, "item");
        assert_eq!(
            parsed.root.children[0].namespace.as_deref(),
            Some("urn:test")
        );
        assert_eq!(parsed.root.children[0].text, "hi <ok> raw <tag>");
        assert_eq!(parsed.root.children[1].name, "other");

        let default_ns =
            crate::parse_xml_document(r#"<root xmlns="urn:default"><child/></root>"#).unwrap();
        assert_eq!(default_ns.root.namespace.as_deref(), Some("urn:default"));
        assert_eq!(
            default_ns.root.children[0].namespace.as_deref(),
            Some("urn:default")
        );

        let dtd = r#"<!DOCTYPE root [<!ENTITY msg "hello &amp; world">]><root><item>&msg;</item></root>"#;
        let parsed_dtd = crate::parse_xml_document(dtd).unwrap();
        assert_eq!(parsed_dtd.root.children[0].text, "hello & world");
        assert!(format_xml(dtd).is_ok());
    }

    #[test]
    fn html_format_handles_void_and_optional_closing_tags() {
        let input = "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Hi</title></head><body><p>One<p>Two<br><img src=\"a.png\"><ul><li>A<li>B</ul><table><tr><td>1<td>2</table></body></html>";
        assert_eq!(
            format_html(input).unwrap(),
            "<!DOCTYPE html>\n<html>\n  <head>\n    <meta charset=\"utf-8\">\n    <title>Hi</title>\n  </head>\n  <body>\n    <p>One</p>\n    <p>\n      Two\n      <br>\n      <img src=\"a.png\">\n    </p>\n    <ul>\n      <li>A</li>\n      <li>B</li>\n    </ul>\n    <table>\n      <tr>\n        <td>1</td>\n        <td>2</td>\n      </tr>\n    </table>\n  </body>\n</html>"
        );
        assert_eq!(
            format_html("<ul><li>one<li>two").unwrap(),
            "<ul>\n  <li>one</li>\n  <li>two</li>\n</ul>"
        );
        let (body, kind) = format_request_body("<div><p>Hello<br>World</div>").unwrap();
        assert_eq!(kind, "HTML");
        assert_eq!(
            body,
            "<div>\n  <p>\n    Hello\n    <br>\n    World\n  </p>\n</div>"
        );
        assert_eq!(
            format_html("   ").unwrap_err().kind,
            "HTML"
        );
    }

    #[test]
    fn xml_errors_report_mismatch_unclosed_and_raw_text() {
        let err = format_xml("<root>\n  <a></b>\n</root>").expect_err("mismatch");
        assert_eq!(err.kind, "XML");
        assert_eq!(err.line, 2);
        assert!(err.message.contains("标签 `<a>` 与闭合标签 `</b>` 不匹配"));
        let err = format_xml("<root>\n  <a>").expect_err("unclosed");
        assert_eq!(err.line, 2);
        assert!(err.message.contains("标签 `<a>` 未闭合"));
        let err = format_xml("<root><a></a>").expect_err("unclosed root");
        assert_eq!(err.line, 1);
        assert!(err.message.contains("标签 `<root>` 未闭合"));
        let err = format_xml("<root><a").expect_err("unterminated");
        assert_eq!(err.line, 1);
        assert!(err.message.contains("标签未闭合"));
        let err = format_xml("<root><!-- open").expect_err("comment");
        assert!(err.message.contains("注释未闭合"));
        assert!(format_xml("   ").unwrap_err().message.contains("XML 内容为空"));

        let err = format_xml("<root><x:item/></root>").expect_err("unknown namespace");
        assert!(
            err.message.contains("未绑定的命名空间前缀 `x`"),
            "{err}"
        );
        let err = format_xml("<root>&missing;</root>").expect_err("unknown entity");
        assert!(
            err.message.contains("未定义的实体引用 `&missing;`"),
            "{err}"
        );
        let err = format_xml("<root a=\"1\" a=\"2\"/>").expect_err("duplicate attribute");
        assert!(err.message.contains("属性 `a` 重复"), "{err}");
        let err = format_xml(
            "<!DOCTYPE root [<!ENTITY a \"&b;\"><!ENTITY b \"&a;\">]><root>&a;</root>",
        )
        .expect_err("entity loop");
        assert!(err.message.contains("实体引用存在循环"), "{err}");
    }
}
