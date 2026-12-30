//! Lightweight Markdown parser (REQ-17) used by the request description
//! editor/preview. Supports headings, paragraphs, blockquotes, ordered and
//! unordered lists, task lists, GFM tables, fenced code blocks, horizontal
//! rules and inline bold / italic / bold-italic / strikethrough / nested
//! emphasis / code / links.

/// Table column alignment (`:---`, `:---:`, `---:`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAlign {
    Left,
    Center,
    Right,
}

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
    /// GFM task list item (`- [ ]` / `- [x]`).
    TaskItem {
        checked: bool,
        indent: usize,
        spans: Vec<InlineSpan>,
    },
    /// GFM pipe table; cell contents are inline Markdown source.
    Table {
        headers: Vec<String>,
        aligns: Vec<TableAlign>,
        rows: Vec<Vec<String>>,
    },
    Rule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineSpan {
    Text(String),
    Bold(String),
    Italic(String),
    /// `***text***` (bold + italic).
    BoldItalic(String),
    /// `~~text~~` (strikethrough).
    Strike(String),
    /// Combined emphasis produced by nested markers, e.g. `**a *b* c**` or
    /// `~~**x**~~`.
    Styled {
        text: String,
        bold: bool,
        italic: bool,
        strike: bool,
    },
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

const MAX_EMPHASIS_DEPTH: usize = 6;

fn find_triple(chars: &[char], start: usize, delim: char) -> Option<usize> {
    let mut i = start;
    while i + 2 < chars.len() {
        if chars[i] == delim && chars[i + 1] == delim && chars[i + 2] == delim {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Find a single emphasis delimiter, skipping `**` / `__` pairs so
/// `*italic **bold** end*` closes at the trailing single marker.
fn find_single_delim(chars: &[char], start: usize, delim: char) -> Option<usize> {
    let mut i = start;
    while i < chars.len() {
        if chars[i] == delim {
            let prev_same = i > start && chars[i - 1] == delim;
            let next_same = chars.get(i + 1) == Some(&delim);
            if !prev_same && !next_same {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn styled_span(text: String, bold: bool, italic: bool, strike: bool) -> InlineSpan {
    match (bold, italic, strike) {
        (true, false, false) => InlineSpan::Bold(text),
        (false, true, false) => InlineSpan::Italic(text),
        (true, true, false) => InlineSpan::BoldItalic(text),
        (false, false, true) => InlineSpan::Strike(text),
        _ => InlineSpan::Styled {
            text,
            bold,
            italic,
            strike,
        },
    }
}

/// Add emphasis flags to every text-bearing span from an inner parse.
fn merge_style(span: InlineSpan, bold: bool, italic: bool, strike: bool) -> InlineSpan {
    match span {
        InlineSpan::Text(text) => styled_span(text, bold, italic, strike),
        InlineSpan::Bold(text) => styled_span(text, true, italic, strike),
        InlineSpan::Italic(text) => styled_span(text, bold, true, strike),
        InlineSpan::BoldItalic(text) => styled_span(text, true, true, strike),
        InlineSpan::Strike(text) => styled_span(text, bold, italic, true),
        InlineSpan::Styled {
            text,
            bold: b,
            italic: i,
            strike: s,
        } => styled_span(text, b || bold, i || italic, s || strike),
        other => other,
    }
}

/// Parse inline Markdown spans; unmatched markers remain literal text.
pub fn parse_inline(text: &str) -> Vec<InlineSpan> {
    parse_inline_depth(text, 0)
}

fn parse_inline_depth(text: &str, depth: usize) -> Vec<InlineSpan> {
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
        if depth < MAX_EMPHASIS_DEPTH {
            // ~~strikethrough~~
            if chars[i] == '~' && chars.get(i + 1) == Some(&'~') {
                if let Some(end) = find_pair(&chars, i + 2, '~', '~') {
                    if end > i + 2 {
                        let inner: String = chars[i + 2..end].iter().collect();
                        let inner_spans = parse_inline_depth(&inner, depth + 1);
                        flush(&mut plain, &mut spans);
                        for span in inner_spans {
                            spans.push(merge_style(span, false, false, true));
                        }
                        i = end + 2;
                        continue;
                    }
                }
            }
            if chars[i] == '*' || chars[i] == '_' {
                let delim = chars[i];
                // ***bold italic*** / ___bold italic___
                if chars.get(i + 1) == Some(&delim) && chars.get(i + 2) == Some(&delim) {
                    if let Some(end) = find_triple(&chars, i + 3, delim) {
                        if end > i + 3 {
                            let inner: String = chars[i + 3..end].iter().collect();
                            let inner_spans = parse_inline_depth(&inner, depth + 1);
                            flush(&mut plain, &mut spans);
                            for span in inner_spans {
                                spans.push(merge_style(span, true, true, false));
                            }
                            i = end + 3;
                            continue;
                        }
                    }
                }
                // **bold** / __bold__
                if chars.get(i + 1) == Some(&delim) {
                    if let Some(end) = find_pair(&chars, i + 2, delim, delim) {
                        if end > i + 2 {
                            let inner: String = chars[i + 2..end].iter().collect();
                            let inner_spans = parse_inline_depth(&inner, depth + 1);
                            flush(&mut plain, &mut spans);
                            for span in inner_spans {
                                spans.push(merge_style(span, true, false, false));
                            }
                            i = end + 2;
                            continue;
                        }
                    }
                }
                // *italic* / _italic_ (skip ** pairs inside)
                if let Some(end) = find_single_delim(&chars, i + 1, delim) {
                    if end > i + 1 {
                        let inner: String = chars[i + 1..end].iter().collect();
                        let inner_spans = parse_inline_depth(&inner, depth + 1);
                        flush(&mut plain, &mut spans);
                        for span in inner_spans {
                            spans.push(merge_style(span, false, true, false));
                        }
                        i = end + 1;
                        continue;
                    }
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

fn parse_task_marker(text: &str) -> Option<(bool, &str)> {
    let rest = text.trim_start();
    let mut chars = rest.chars();
    if chars.next()? != '[' {
        return None;
    }
    let mark = chars.next()?;
    if chars.next()? != ']' {
        return None;
    }
    let checked = match mark {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let after = &rest[3..];
    if after.is_empty() {
        return Some((checked, ""));
    }
    after
        .strip_prefix(' ')
        .map(|rest| (checked, rest.trim()))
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
            let text = text.trim();
            if let Some((checked, task_text)) = parse_task_marker(text) {
                return Some(MarkdownBlock::TaskItem {
                    checked,
                    indent: leading / 2,
                    spans: parse_inline(task_text),
                });
            }
            return Some(MarkdownBlock::ListItem {
                ordered: false,
                index: None,
                indent: leading / 2,
                spans: parse_inline(text),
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

/// Split one GFM table row on unescaped `|`; optional outer pipes are ignored.
fn split_table_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix('|').unwrap_or(trimmed);
    let mut cells: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if chars.peek() == Some(&'|') {
                cur.push('|');
                chars.next();
                continue;
            }
            cur.push(ch);
        } else if ch == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn parse_table_align(cell: &str) -> Option<TableAlign> {
    let trimmed = cell.trim();
    let left = trimmed.starts_with(':');
    let right = trimmed.ends_with(':');
    let core = trimmed.trim_matches(':');
    if core.is_empty() || !core.chars().all(|c| c == '-') {
        return None;
    }
    Some(match (left, right) {
        (true, true) => TableAlign::Center,
        (false, true) => TableAlign::Right,
        _ => TableAlign::Left,
    })
}

/// Parse a GFM pipe table starting at `start` (header + delimiter + body).
fn parse_table(lines: &[&str], start: usize) -> Option<(MarkdownBlock, usize)> {
    if start + 1 >= lines.len() {
        return None;
    }
    let header_line = lines[start].trim();
    if !header_line.contains('|') {
        return None;
    }
    if header_line.starts_with('#')
        || header_line.starts_with('>')
        || header_line.starts_with("```")
        || header_line.starts_with("~~~")
    {
        return None;
    }
    let delim_line = lines[start + 1].trim();
    if !delim_line.contains('|') || !delim_line.contains('-') {
        return None;
    }
    let headers = split_table_row(header_line);
    let delim_cells = split_table_row(delim_line);
    if headers.is_empty() || delim_cells.len() != headers.len() {
        return None;
    }
    let mut aligns = Vec::with_capacity(delim_cells.len());
    for cell in &delim_cells {
        aligns.push(parse_table_align(cell)?);
    }
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut i = start + 2;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() || !line.contains('|') {
            break;
        }
        if line.starts_with("```") || line.starts_with("~~~") {
            break;
        }
        let mut cells = split_table_row(line);
        cells.resize(headers.len(), String::new());
        rows.push(cells);
        i += 1;
    }
    Some((MarkdownBlock::Table { headers, aligns, rows }, i))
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
        if let Some((table, next_i)) = parse_table(&lines, i) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(table);
            i = next_i;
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
    fn markdown_parses_tables_task_lists_and_nested_emphasis() {
        let source = "| 名称 | 数量 | 备注 |\n| :--- | ---: | :---: |\n| 苹果 | 3 | **新鲜** |\n| 梨 \\| 进口 | 5 | `甜` |\n\n- [ ] 待办事项\n- [x] 已完成 *重点*\n  - [X] 子任务\n\nafter";
        let blocks = parse_markdown(source);
        assert_eq!(
            blocks[0],
            MarkdownBlock::Table {
                headers: vec!["名称".into(), "数量".into(), "备注".into()],
                aligns: vec![TableAlign::Left, TableAlign::Right, TableAlign::Center],
                rows: vec![
                    vec!["苹果".into(), "3".into(), "**新鲜**".into()],
                    vec!["梨 | 进口".into(), "5".into(), "`甜`".into()],
                ],
            }
        );
        assert_eq!(
            blocks[1],
            MarkdownBlock::TaskItem {
                checked: false,
                indent: 0,
                spans: vec![InlineSpan::Text("待办事项".into())],
            }
        );
        assert_eq!(
            blocks[2],
            MarkdownBlock::TaskItem {
                checked: true,
                indent: 0,
                spans: vec![
                    InlineSpan::Text("已完成 ".into()),
                    InlineSpan::Italic("重点".into()),
                ],
            }
        );
        assert_eq!(
            blocks[3],
            MarkdownBlock::TaskItem {
                checked: true,
                indent: 1,
                spans: vec![InlineSpan::Text("子任务".into())],
            }
        );
        assert_eq!(
            blocks[4],
            MarkdownBlock::Paragraph {
                spans: vec![InlineSpan::Text("after".into())],
            }
        );

        // Nested emphasis and strikethrough.
        assert_eq!(
            parse_inline("**粗体 *斜体* 尾** ~~删除~~ ***双粗斜***"),
            vec![
                InlineSpan::Bold("粗体 ".into()),
                InlineSpan::BoldItalic("斜体".into()),
                InlineSpan::Bold(" 尾".into()),
                InlineSpan::Text(" ".into()),
                InlineSpan::Strike("删除".into()),
                InlineSpan::Text(" ".into()),
                InlineSpan::BoldItalic("双粗斜".into()),
            ]
        );
        assert_eq!(
            parse_inline("*斜体 **粗体** 尾* 与 ~~**删除粗体**~~"),
            vec![
                InlineSpan::Italic("斜体 ".into()),
                InlineSpan::BoldItalic("粗体".into()),
                InlineSpan::Italic(" 尾".into()),
                InlineSpan::Text(" 与 ".into()),
                InlineSpan::Styled {
                    text: "删除粗体".into(),
                    bold: true,
                    italic: false,
                    strike: true,
                },
            ]
        );
        // Simple markers keep their flat variants and unmatched markers stay literal.
        assert_eq!(parse_inline("**粗** *斜*"), vec![
            InlineSpan::Bold("粗".into()),
            InlineSpan::Text(" ".into()),
            InlineSpan::Italic("斜".into()),
        ]);
        assert_eq!(parse_inline("~~未闭合 和 **未闭合"), vec![InlineSpan::Text("~~未闭合 和 **未闭合".into())]);
        // A delimiter row alone is not a table.
        assert_eq!(parse_markdown("---"), vec![MarkdownBlock::Rule]);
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
