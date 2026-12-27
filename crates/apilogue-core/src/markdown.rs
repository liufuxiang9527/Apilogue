//! Lightweight Markdown parser (REQ-17) used by the request description
//! editor/preview. Supports headings, paragraphs, blockquotes, ordered and
//! unordered lists, fenced code blocks, horizontal rules and inline bold /
//! italic / code / links.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading {
        level: u8,
        spans: Vec<InlineSpan>,
    },
    Paragraph {
        spans: Vec<InlineSpan>,
    },
    CodeBlock {
        language: Option<String>,
        code: String,
    },
    Quote {
        spans: Vec<InlineSpan>,
    },
    ListItem {
        ordered: bool,
        index: Option<usize>,
        indent: usize,
        spans: Vec<InlineSpan>,
    },
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    Code(String),
    Link { text: String, url: String },
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    let mut i = start;
    while i < chars.len() {
        if chars[i] == target {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_pair(chars: &[char], start: usize, first: char, second: char) -> Option<usize> {
    let mut i = start;
    while i + 1 < chars.len() {
        if chars[i] == first && chars[i + 1] == second {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Parse inline Markdown spans; unmatched markers remain literal text.
pub fn parse_inline(text: &str) -> Vec<InlineSpan> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans: Vec<InlineSpan> = Vec::new();
    let mut plain = String::new();
    let mut i = 0usize;
    let flush = |plain: &mut String, spans: &mut Vec<InlineSpan>| {
        if !plain.is_empty() {
            spans.push(InlineSpan::Text(std::mem::take(plain)));
        }
    };
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1].is_ascii_punctuation() {
            plain.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            if let Some(end) = find_char(&chars, i + 1, '`') {
                if end > i + 1 {
                    flush(&mut plain, &mut spans);
                    spans.push(InlineSpan::Code(chars[i + 1..end].iter().collect()));
                    i = end + 1;
                    continue;
                }
            }
        }
        if chars[i] == '[' {
            if let Some(close_bracket) = find_char(&chars, i + 1, ']') {
                if chars.get(close_bracket + 1) == Some(&'(') {
                    if let Some(close_paren) = find_char(&chars, close_bracket + 2, ')') {
                        if close_paren > close_bracket + 2 {
                            let text: String = chars[i + 1..close_bracket].iter().collect();
                            let url: String =
                                chars[close_bracket + 2..close_paren].iter().collect();
                            flush(&mut plain, &mut spans);
                            spans.push(InlineSpan::Link { text, url });
                            i = close_paren + 1;
                            continue;
                        }
                    }
                }
            }
        }
        if (chars[i] == '*' || chars[i] == '_') && chars.get(i + 1) == Some(&chars[i]) {
            let delim = chars[i];
            if let Some(end) = find_pair(&chars, i + 2, delim, delim) {
                if end > i + 2 {
                    flush(&mut plain, &mut spans);
                    let inner: String = chars[i + 2..end].iter().collect();
                    spans.push(InlineSpan::Bold(inner));
                    i = end + 2;
                    continue;
                }
            }
        }
        if chars[i] == '*' || chars[i] == '_' {
            let delim = chars[i];
            if let Some(end) = find_char(&chars, i + 1, delim) {
                if end > i + 1 {
                    flush(&mut plain, &mut spans);
                    let inner: String = chars[i + 1..end].iter().collect();
                    spans.push(InlineSpan::Italic(inner));
                    i = end + 1;
                    continue;
                }
            }
        }
        plain.push(chars[i]);
        i += 1;
    }
    flush(&mut plain, &mut spans);
    spans
}

fn parse_heading(line: &str) -> Option<(u8, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &line[level..];
    if rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t') {
        Some((level as u8, rest.trim()))
    } else {
        None
    }
}

fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 3 {
        return false;
    }
    let first = compact.chars().next().unwrap_or(' ');
    matches!(first, '-' | '*' | '_') && compact.chars().all(|c| c == first)
}

fn parse_list_item(line: &str) -> Option<MarkdownBlock> {
    let leading: usize = line
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum();
    let rest = line.trim_start_matches([' ', '\t']);
    for marker in ['-', '*', '+'] {
        if let Some(text) = rest.strip_prefix(&format!("{marker} ")) {
            return Some(MarkdownBlock::ListItem {
                ordered: false,
                index: None,
                indent: leading / 2,
                spans: parse_inline(text.trim()),
            });
        }
        if rest == marker.to_string() {
            return Some(MarkdownBlock::ListItem {
                ordered: false,
                index: None,
                indent: leading / 2,
                spans: Vec::new(),
            });
        }
    }
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let after = &rest[digits.len()..];
    let text = after
        .strip_prefix(". ")
        .or_else(|| after.strip_prefix(") "))?;
    Some(MarkdownBlock::ListItem {
        ordered: true,
        index: digits.parse::<usize>().ok(),
        indent: leading / 2,
        spans: parse_inline(text.trim()),
    })
}

fn flush_paragraph(blocks: &mut Vec<MarkdownBlock>, paragraph: &mut Vec<String>) {
    if paragraph.is_empty() {
        return;
    }
    let text = paragraph.join(" ");
    paragraph.clear();
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        blocks.push(MarkdownBlock::Paragraph {
            spans: parse_inline(trimmed),
        });
    }
}

/// Parse Markdown source into preview blocks.
pub fn parse_markdown(source: &str) -> Vec<MarkdownBlock> {
    let lines: Vec<&str> = source.lines().collect();
    let mut blocks: Vec<MarkdownBlock> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            flush_paragraph(&mut blocks, &mut paragraph);
            let fence = trimmed.chars().next().unwrap_or('`');
            let language = trimmed.trim_start_matches(fence).trim();
            let language = if language.is_empty() {
                None
            } else {
                Some(language.to_string())
            };
            let mut code_lines: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() {
                let line_trimmed = lines[i].trim();
                if line_trimmed.starts_with("```") || line_trimmed.starts_with("~~~") {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(MarkdownBlock::CodeBlock {
                language,
                code: code_lines.join("\n"),
            });
            continue;
        }
        if trimmed.is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph);
            i += 1;
            continue;
        }
        if let Some((level, content)) = parse_heading(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(MarkdownBlock::Heading {
                level,
                spans: parse_inline(content),
            });
            i += 1;
            continue;
        }
        if is_rule(trimmed) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(MarkdownBlock::Rule);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('>') {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut quote_lines: Vec<String> = vec![rest.trim().to_string()];
            i += 1;
            while i < lines.len() {
                if let Some(more) = lines[i].trim().strip_prefix('>') {
                    quote_lines.push(more.trim().to_string());
                    i += 1;
                } else {
                    break;
                }
            }
            let text = quote_lines.join(" ");
            let text = text.trim();
            if !text.is_empty() {
                blocks.push(MarkdownBlock::Quote {
                    spans: parse_inline(text),
                });
            }
            continue;
        }
        if let Some(item) = parse_list_item(raw) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(item);
            i += 1;
            continue;
        }
        paragraph.push(trimmed.to_string());
        i += 1;
    }
    flush_paragraph(&mut blocks, &mut paragraph);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_parses_headings_lists_quotes_code_and_inline() {
        let source = "# 标题 **粗体**\n\n段落包含 *斜体*、`code` 与 [链接](https://example.com)。\n第二行\n\n> 引用第一行\n> 引用第二行\n\n- 项一\n  - 子项\n1. 有序一\n2. 有序二\n\n---\n\n```json\n{\"a\":1}\n```";
        let blocks = parse_markdown(source);
        assert_eq!(blocks[0], MarkdownBlock::Heading {
            level: 1,
            spans: vec![
                InlineSpan::Text("标题 ".into()),
                InlineSpan::Bold("粗体".into()),
            ],
        });
        assert_eq!(blocks[1], MarkdownBlock::Paragraph {
            spans: vec![
                InlineSpan::Text("段落包含 ".into()),
                InlineSpan::Italic("斜体".into()),
                InlineSpan::Text("、".into()),
                InlineSpan::Code("code".into()),
                InlineSpan::Text(" 与 ".into()),
                InlineSpan::Link {
                    text: "链接".into(),
                    url: "https://example.com".into(),
                },
                InlineSpan::Text("。 第二行".into()),
            ],
        });
        assert_eq!(blocks[2], MarkdownBlock::Quote {
            spans: vec![InlineSpan::Text("引用第一行 引用第二行".into())],
        });
        assert_eq!(blocks[3], MarkdownBlock::ListItem {
            ordered: false,
            index: None,
            indent: 0,
            spans: vec![InlineSpan::Text("项一".into())],
        });
        assert_eq!(blocks[4], MarkdownBlock::ListItem {
            ordered: false,
            index: None,
            indent: 1,
            spans: vec![InlineSpan::Text("子项".into())],
        });
        assert_eq!(blocks[5], MarkdownBlock::ListItem {
            ordered: true,
            index: Some(1),
            indent: 0,
            spans: vec![InlineSpan::Text("有序一".into())],
        });
        assert_eq!(blocks[6], MarkdownBlock::ListItem {
            ordered: true,
            index: Some(2),
            indent: 0,
            spans: vec![InlineSpan::Text("有序二".into())],
        });
        assert_eq!(blocks[7], MarkdownBlock::Rule);
        assert_eq!(blocks[8], MarkdownBlock::CodeBlock {
            language: Some("json".into()),
            code: "{\"a\":1}".into(),
        });
    }

    #[test]
    fn markdown_handles_empty_input_unclosed_fences_and_escapes() {
        assert!(parse_markdown("").is_empty());
        assert!(parse_markdown("  \n\n\t").is_empty());
        let blocks = parse_markdown("```rust\nlet a = 1;\n");
        assert_eq!(
            blocks,
            vec![MarkdownBlock::CodeBlock {
                language: Some("rust".into()),
                code: "let a = 1;".into(),
            }]
        );
        assert_eq!(
            parse_inline(r"\*not italic\* and **open"),
            vec![InlineSpan::Text("*not italic* and **open".into())]
        );
        assert_eq!(
            parse_inline("a _b_ **c** `d` [e](f)"),
            vec![
                InlineSpan::Text("a ".into()),
                InlineSpan::Italic("b".into()),
                InlineSpan::Text(" ".into()),
                InlineSpan::Bold("c".into()),
                InlineSpan::Text(" ".into()),
                InlineSpan::Code("d".into()),
                InlineSpan::Text(" ".into()),
                InlineSpan::Link {
                    text: "e".into(),
                    url: "f".into(),
                },
            ]
        );
    }
}
