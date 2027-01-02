//! SCR-20: lightweight source instrumentation for the JavaScript debugger.
//!
//! Inserts `__apilogueDebug(line, locals)` hooks at executable line starts
//! without adding or removing newlines, so stack line numbers stay unchanged.
//! The lexer is deliberately conservative: lines inside strings, template
//! literals, comments, object literals or multi-line expressions are skipped.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstrumentedScript {
    pub source: String,
    pub executable_lines: Vec<u32>,
    pub variables: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokKind {
    Ident,
    Keyword,
    Number,
    String,
    Template,
    Regex,
    Punct,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: TokKind,
    text: String,
    start: usize,
    line: u32,
}

const KEYWORDS: &[&str] = &[
    "async", "await", "break", "case", "catch", "class", "const", "continue", "debugger",
    "default", "delete", "do", "else", "export", "extends", "false", "finally", "for", "from",
    "function", "if", "import", "in", "instanceof", "let", "new", "null", "of", "return", "static",
    "super", "switch", "this", "throw", "true", "try", "typeof", "var", "void", "while", "with",
    "yield",
];

fn is_keyword(text: &str) -> bool {
    KEYWORDS.contains(&text)
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '$' || !c.is_ascii()
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

const MULTI_OPS: &[&str] = &[
    ">>>=", "===", "!==", "**=", "<<=", ">>=", "&&=", "||=", "??=", ">>>", "=>", "==", "!=",
    "<=", ">=", "&&", "||", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "<<", ">>", "**", "...",
];

struct Lexer<'a> {
    src: &'a str,
    pos: usize,
    line: u32,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn starts_with(&self, text: &str) -> bool {
        self.src[self.pos..].starts_with(text)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    fn skip_line_comment(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.bump();
        }
    }

    fn skip_block_comment(&mut self) {
        self.bump();
        self.bump();
        while let Some(c) = self.peek() {
            if c == '*' && self.starts_with("*/") {
                self.bump();
                self.bump();
                return;
            }
            self.bump();
            if c == '\0' {
                return;
            }
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.starts_with("//") => self.skip_line_comment(),
                Some('/') if self.starts_with("/*") => self.skip_block_comment(),
                _ => return,
            }
        }
    }

    fn skip_quoted(&mut self, quote: char) {
        self.bump();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.bump();
                self.bump();
            } else if c == quote {
                self.bump();
                return;
            } else {
                self.bump();
            }
        }
    }

    fn skip_template(&mut self) {
        self.bump();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.bump();
                self.bump();
            } else if c == '`' {
                self.bump();
                return;
            } else if c == '$' && self.starts_with("${") {
                self.bump();
                self.bump();
                self.skip_template_expression();
            } else {
                self.bump();
            }
        }
    }

    fn skip_template_expression(&mut self) {
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            match c {
                '\'' | '"' => self.skip_quoted(c),
                '`' => self.skip_template(),
                '/' if self.starts_with("//") => self.skip_line_comment(),
                '/' if self.starts_with("/*") => self.skip_block_comment(),
                '{' => {
                    depth += 1;
                    self.bump();
                }
                '}' => {
                    depth -= 1;
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn try_scan_regex(&mut self) -> Option<(usize, usize)> {
        let save_pos = self.pos;
        let save_line = self.line;
        self.bump();
        let mut in_class = false;
        let mut closed = false;
        while let Some(c) = self.peek() {
            if c == '\n' || c == '\r' {
                break;
            }
            if c == '\\' {
                self.bump();
                self.bump();
            } else if c == '[' {
                in_class = true;
                self.bump();
            } else if c == ']' {
                in_class = false;
                self.bump();
            } else if c == '/' && !in_class {
                self.bump();
                closed = true;
                break;
            } else {
                self.bump();
            }
        }
        if closed {
            while let Some(c) = self.peek() {
                if c.is_ascii_alphabetic() {
                    self.bump();
                } else {
                    break;
                }
            }
            Some((save_pos, self.pos))
        } else {
            self.pos = save_pos;
            self.line = save_line;
            None
        }
    }
}

fn tokenize(src: &str) -> Vec<Tok> {
    let mut lexer = Lexer::new(src);
    let mut tokens = Vec::new();
    let mut regex_allowed = true;
    loop {
        lexer.skip_whitespace_and_comments();
        let Some(c) = lexer.peek() else {
            break;
        };
        let start = lexer.pos;
        let line = lexer.line;
        if is_ident_start(c) {
            let mut text = String::new();
            while let Some(ch) = lexer.peek() {
                if is_ident_continue(ch) {
                    text.push(ch);
                    lexer.bump();
                } else {
                    break;
                }
            }
            let kind = if is_keyword(&text) {
                TokKind::Keyword
            } else {
                TokKind::Ident
            };
            regex_allowed = matches!(kind, TokKind::Keyword)
                && !matches!(
                    text.as_str(),
                    "this" | "super" | "true" | "false" | "null"
                );
            tokens.push(Tok {
                kind,
                text,
                start,
                line,
            });
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && src[lexer.pos + 1..].chars().next().is_some_and(|n| n.is_ascii_digit())) {
            let mut text = String::new();
            while let Some(ch) = lexer.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
                    text.push(ch);
                    lexer.bump();
                } else {
                    break;
                }
            }
            tokens.push(Tok {
                kind: TokKind::Number,
                text,
                start,
                line,
            });
            regex_allowed = false;
            continue;
        }
        if c == '\'' || c == '"' {
            let mut text = String::new();
            let quote = c;
            text.push(c);
            lexer.bump();
            while let Some(ch) = lexer.peek() {
                if ch == '\\' {
                    text.push(ch);
                    lexer.bump();
                    if let Some(escaped) = lexer.bump() {
                        text.push(escaped);
                    }
                } else if ch == quote {
                    text.push(ch);
                    lexer.bump();
                    break;
                } else {
                    text.push(ch);
                    lexer.bump();
                }
            }
            tokens.push(Tok {
                kind: TokKind::String,
                text,
                start,
                line,
            });
            regex_allowed = false;
            continue;
        }
        if c == '`' {
            let text_start = lexer.pos;
            lexer.skip_template();
            let text = src[text_start..lexer.pos].to_string();
            tokens.push(Tok {
                kind: TokKind::Template,
                text,
                start,
                line,
            });
            regex_allowed = false;
            continue;
        }
        if c == '/' {
            if regex_allowed {
                if let Some((s, e)) = lexer.try_scan_regex() {
                    tokens.push(Tok {
                        kind: TokKind::Regex,
                        text: src[s..e].to_string(),
                        start: s,
                        line,
                    });
                    regex_allowed = false;
                    continue;
                }
            }
            if lexer.starts_with("/=") {
                lexer.bump();
                lexer.bump();
                tokens.push(Tok {
                    kind: TokKind::Punct,
                    text: "/=".into(),
                    start,
                    line,
                });
            } else {
                lexer.bump();
                tokens.push(Tok {
                    kind: TokKind::Punct,
                    text: "/".into(),
                    start,
                    line,
                });
            }
            regex_allowed = true;
            continue;
        }
        let mut matched = None;
        for op in MULTI_OPS {
            if lexer.starts_with(op) {
                matched = Some(*op);
                break;
            }
        }
        let text = if let Some(op) = matched {
            for _ in op.chars() {
                lexer.bump();
            }
            op.to_string()
        } else {
            let mut s = String::new();
            s.push(c);
            lexer.bump();
            s
        };
        regex_allowed = !matches!(text.as_str(), ")" | "]" | "}" | "++" | "--");
        tokens.push(Tok {
            kind: TokKind::Punct,
            text,
            start,
            line,
        });
    }
    tokens
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BraceKind {
    Block,
    Object,
}

#[derive(Clone, Copy, Debug)]
struct Ctx {
    kind: BraceKind,
    base_paren: usize,
    base_bracket: usize,
}

fn classify_brace(i: usize, tokens: &[Tok], open_kind: &[Option<BraceKind>], closes_block: &[bool]) -> BraceKind {
    if i == 0 {
        return BraceKind::Block;
    }
    let prev = &tokens[i - 1];
    match prev.text.as_str() {
        ")" | "=>" | "else" | "try" | "catch" | "finally" | "do" | ";" => BraceKind::Block,
        "{" => open_kind[i - 1].unwrap_or(BraceKind::Object),
        "}" => {
            if closes_block[i - 1] {
                BraceKind::Block
            } else {
                BraceKind::Object
            }
        }
        _ => {
            if tokens[..i]
                .iter()
                .rev()
                .take_while(|t| t.line == prev.line)
                .any(|t| t.text == "class")
            {
                BraceKind::Block
            } else {
                BraceKind::Object
            }
        }
    }
}

fn can_end_statement(prev: &Tok) -> bool {
    match prev.kind {
        TokKind::Ident | TokKind::Number | TokKind::String | TokKind::Template | TokKind::Regex => true,
        TokKind::Keyword => matches!(
            prev.text.as_str(),
            "this" | "super" | "true" | "false" | "null" | "return" | "break" | "continue" | "debugger"
        ),
        TokKind::Punct => matches!(prev.text.as_str(), "]" | "++" | "--"),
    }
}

fn is_continuation_start(token: &Tok) -> bool {
    if token.kind == TokKind::Keyword {
        return matches!(
            token.text.as_str(),
            "else" | "catch" | "finally" | "while" | "case" | "default" | "in" | "instanceof"
        );
    }
    if token.kind == TokKind::Template {
        return true;
    }
    let text = token.text.as_str();
    if matches!(
        text,
        ")" | "]" | "}" | "," | ";" | "." | "?." | "?" | ":" | "(" | "[" | "=" | "=>" | "&&"
            | "||" | "??"
    ) {
        return true;
    }
    text.starts_with([
        '+', '-', '*', '/', '%', '=', '&', '|', '^', '<', '>', '!', '~', '?', ':',
    ].as_ref())
}

fn first_non_ws_per_line(src: &str) -> BTreeMap<u32, usize> {
    let mut out = BTreeMap::new();
    let mut line = 1u32;
    let mut offset = 0usize;
    for raw_line in src.split_inclusive('\n') {
        let line_len = raw_line.len();
        let mut rel = 0usize;
        for ch in raw_line.chars() {
            if ch == ' ' || ch == '\t' || ch == '\r' || ch == '\n' {
                rel += ch.len_utf8();
            } else {
                out.insert(line, offset + rel);
                break;
            }
        }
        offset += line_len;
        if raw_line.ends_with('\n') {
            line += 1;
        }
    }
    if !src.ends_with('\n') && src.is_empty() {
        // no tokens anyway
    }
    out
}

fn collect_identifiers(tokens: &[Tok], from: usize, to: usize, out: &mut BTreeSet<String>) {
    for token in tokens.iter().take(to).skip(from) {
        if token.kind == TokKind::Ident {
            out.insert(token.text.clone());
        }
    }
}

fn collect_variable_names(tokens: &[Tok]) -> Vec<String> {
    let mut vars = BTreeSet::new();
    let mut i = 0usize;
    while i < tokens.len() {
        let text = tokens[i].text.as_str();
        if matches!(text, "let" | "const" | "var") {
            let mut j = i + 1;
            loop {
                if j >= tokens.len() {
                    break;
                }
                // Binding pattern.
                match tokens[j].text.as_str() {
                    "{" | "[" => {
                        let open = tokens[j].text.clone();
                        let close = if open == "{" { "}" } else { "]" };
                        let mut depth = 0usize;
                        let start = j;
                        while j < tokens.len() {
                            if tokens[j].text == open {
                                depth += 1;
                            } else if tokens[j].text == close {
                                depth -= 1;
                                if depth == 0 {
                                    j += 1;
                                    break;
                                }
                            }
                            j += 1;
                        }
                        for k in start..j.min(tokens.len()) {
                            if tokens[k].kind == TokKind::Ident {
                                let next_is_colon = tokens.get(k + 1).map(|t| t.text == ":").unwrap_or(false);
                                let prev_is_dot = k > 0 && tokens[k - 1].text == ".";
                                if !next_is_colon && !prev_is_dot {
                                    vars.insert(tokens[k].text.clone());
                                }
                            }
                        }
                    }
                    _ => {
                        if tokens[j].kind == TokKind::Ident {
                            vars.insert(tokens[j].text.clone());
                            j += 1;
                        } else {
                            break;
                        }
                    }
                }
                if j < tokens.len() && tokens[j].text == "=" {
                    j += 1;
                    let mut depth = 0usize;
                    while j < tokens.len() {
                        let t = &tokens[j];
                        if matches!(t.text.as_str(), "(" | "[" | "{") {
                            depth += 1;
                        } else if matches!(t.text.as_str(), ")" | "]" | "}") {
                            if depth == 0 {
                                break;
                            }
                            depth -= 1;
                        }
                        if depth == 0 && t.text == ";" {
                            j += 1;
                            break;
                        }
                        if depth == 0 && t.text == "," {
                            j += 1;
                            break;
                        }
                        if depth == 0 && j > i && t.line > tokens[j - 1].line {
                            if can_end_statement(&tokens[j - 1]) && !is_continuation_start(t) {
                                break;
                            }
                        }
                        j += 1;
                    }
                }
                if j >= tokens.len() || tokens[j].text == ";" {
                    if j < tokens.len() {
                        j += 1;
                    }
                    break;
                }
                if tokens[j].text == "," {
                    j += 1;
                    continue;
                }
                break;
            }
            i = j;
            continue;
        }
        if text == "function" {
            if let Some(next) = tokens.get(i + 1) {
                if next.kind == TokKind::Ident {
                    vars.insert(next.text.clone());
                }
            }
            if let Some(paren_idx) = tokens
                .iter()
                .enumerate()
                .skip(i + 1)
                .take_while(|(_, t)| t.line == tokens[i].line)
                .find_map(|(idx, t)| (t.text == "(").then_some(idx))
            {
                let mut depth = 0usize;
                let mut j = paren_idx;
                while j < tokens.len() {
                    if tokens[j].text == "(" {
                        depth += 1;
                    } else if tokens[j].text == ")" {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    } else if tokens[j].kind == TokKind::Ident && j > paren_idx {
                        vars.insert(tokens[j].text.clone());
                    }
                    j += 1;
                }
            }
        }
        if text == "catch" && tokens.get(i + 1).map(|t| t.text == "(").unwrap_or(false) {
            let mut depth = 0usize;
            let mut j = i + 1;
            while j < tokens.len() {
                if tokens[j].text == "(" {
                    depth += 1;
                } else if tokens[j].text == ")" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                } else if tokens[j].kind == TokKind::Ident {
                    vars.insert(tokens[j].text.clone());
                }
                j += 1;
            }
        }
        if text == "=>" {
            if let Some(prev) = tokens.get(i.wrapping_sub(1)) {
                if prev.text == ")" {
                    let mut depth = 0usize;
                    let mut j = i;
                    while j > 0 {
                        j -= 1;
                        if tokens[j].text == ")" {
                            depth += 1;
                        } else if tokens[j].text == "(" {
                            depth -= 1;
                            if depth == 0 {
                                collect_identifiers(tokens, j + 1, i - 1, &mut vars);
                                break;
                            }
                        }
                    }
                } else if prev.kind == TokKind::Ident {
                    vars.insert(prev.text.clone());
                }
            }
        }
        i += 1;
    }
    vars.into_iter()
        .filter(|name| !is_keyword(name) && !name.starts_with("__aplg_"))
        .collect()
}

fn hook_code(line: u32, variables: &[String]) -> String {
    if variables.is_empty() {
        return format!(";__apilogueDebug({line});");
    }
    let mut out = format!(";__apilogueDebug({line},(()=>{{const __aplg_s={{}};");
    for name in variables {
        let key = serde_json::to_string(name).unwrap_or_else(|_| format!("\"{name}\""));
        out.push_str("try{__aplg_s[");
        out.push_str(&key);
        out.push(']');
        out.push('=');
        out.push_str(name);
        out.push_str(";}catch(__aplg_e){}");
    }
    out.push_str("return __aplg_s;})());");
    out
}

pub fn instrument_script(script: &str) -> InstrumentedScript {
    let tokens = tokenize(script);
    let variables = collect_variable_names(&tokens);

    let mut ctx_stack = vec![Ctx {
        kind: BraceKind::Block,
        base_paren: 0,
        base_bracket: 0,
    }];
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut context_ok = vec![false; tokens.len()];
    let mut open_kind: Vec<Option<BraceKind>> = vec![None; tokens.len()];
    let mut closes_block = vec![false; tokens.len()];
    for i in 0..tokens.len() {
        let top = *ctx_stack.last().unwrap();
        context_ok[i] = top.kind == BraceKind::Block
            && paren_depth == top.base_paren
            && bracket_depth == top.base_bracket;
        let text = tokens[i].text.as_str();
        match text {
            "(" => paren_depth += 1,
            ")" => paren_depth = paren_depth.saturating_sub(1),
            "[" => bracket_depth += 1,
            "]" => bracket_depth = bracket_depth.saturating_sub(1),
            "{" => {
                let kind = classify_brace(i, &tokens, &open_kind, &closes_block);
                open_kind[i] = Some(kind);
                ctx_stack.push(Ctx {
                    kind,
                    base_paren: paren_depth,
                    base_bracket: bracket_depth,
                });
            }
            "}" => {
                if ctx_stack.len() > 1 {
                    let popped = ctx_stack.pop().unwrap();
                    if popped.kind == BraceKind::Block {
                        closes_block[i] = true;
                    }
                }
            }
            _ => {}
        }
    }

    let lines = first_non_ws_per_line(script);
    let token_at_line_start: BTreeMap<usize, usize> = tokens
        .iter()
        .enumerate()
        .map(|(idx, token)| (token.start, idx))
        .collect();

    let mut insertions: Vec<(usize, u32)> = Vec::new();
    for (line, offset) in &lines {
        let Some(&idx) = token_at_line_start.get(offset) else {
            continue;
        };
        let token = &tokens[idx];
        if !context_ok[idx] {
            continue;
        }
        if is_continuation_start(token) {
            continue;
        }
        if token.kind == TokKind::String {
            let next = tokens.get(idx + 1);
            let next_on_same_line = next.is_some_and(|t| t.line == *line);
            if !next_on_same_line || next.is_some_and(|t| t.text == ";") {
                // Preserve a possible directive prologue such as `"use strict";`.
                continue;
            }
        }
        let allowed = if idx == 0 {
            true
        } else {
            let prev = &tokens[idx - 1];
            if prev.text == ";" {
                true
            } else if prev.text == "{" {
                open_kind[idx - 1] == Some(BraceKind::Block)
            } else if prev.text == "}" {
                true
            } else {
                can_end_statement(prev)
            }
        };
        if allowed {
            insertions.push((*offset, *line));
        }
    }

    let mut source = String::with_capacity(script.len() + insertions.len() * 32);
    let mut cursor = 0usize;
    let mut executable_lines = Vec::new();
    for (offset, line) in &insertions {
        if *offset < cursor {
            continue;
        }
        source.push_str(&script[cursor..*offset]);
        source.push_str(&hook_code(*line, &variables));
        cursor = *offset;
        executable_lines.push(*line);
    }
    source.push_str(&script[cursor..]);

    InstrumentedScript {
        source,
        executable_lines,
        variables,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserts_hooks_without_changing_line_count_and_skips_unsafe_lines() {
        let script = "const token = pm.environment.get('token');\n\
                      // comment\n\
                      pm.test('ok', () => {\n\
                        const a = 1;\n\
                        const obj = {\n\
                          x: 1,\n\
                        };\n\
                        const text = `multi\n\
                      line ${a}`;\n\
                        if (a) {\n\
                          pm.expect(a).to.equal(1);\n\
                        } else {\n\
                          pm.expect(a).to.equal(2);\n\
                        }\n\
                      });\n";
        let result = instrument_script(script);
        assert_eq!(result.source.matches('\n').count(), script.matches('\n').count());
        assert!(result.executable_lines.contains(&1));
        assert!(!result.executable_lines.contains(&2));
        assert!(result.executable_lines.contains(&3));
        assert!(result.executable_lines.contains(&4));
        assert!(!result.executable_lines.contains(&6)); // object property
        assert!(result.executable_lines.contains(&8));
        assert!(!result.executable_lines.contains(&9)); // inside template literal
        assert!(!result.executable_lines.contains(&12)); // else continuation
        assert!(result.executable_lines.contains(&11));
        assert!(result.source.contains("__apilogueDebug(1,"));
        assert!(result.source.contains("__apilogueDebug(11,"));
        assert!(result.variables.contains(&"token".to_string()));
        assert!(result.variables.contains(&"a".to_string()));
        assert!(result.variables.contains(&"obj".to_string()));
        assert!(result.variables.contains(&"text".to_string()));
    }

    #[test]
    fn handles_async_functions_arrows_and_control_flow() {
        let script = "async function main() {\n\
                        let count = 0\n\
                        for (let i = 0; i < 3; i++) {\n\
                          count += i\n\
                        }\n\
                        await Promise.resolve();\n\
                        return count\n\
                      }\n\
                      main().then((value) => {\n\
                        console.log(value)\n\
                      })\n";
        let result = instrument_script(script);
        assert!(result.executable_lines.contains(&1));
        assert!(result.executable_lines.contains(&2));
        assert!(result.executable_lines.contains(&3));
        assert!(result.executable_lines.contains(&4));
        assert!(result.executable_lines.contains(&6));
        assert!(result.executable_lines.contains(&7));
        assert!(result.executable_lines.contains(&10));
        assert!(result.variables.contains(&"main".to_string()));
        assert!(result.variables.contains(&"count".to_string()));
        assert!(result.variables.contains(&"i".to_string()));
        assert!(result.variables.contains(&"value".to_string()));
        assert_eq!(
            result.source.matches('\n').count(),
            script.matches('\n').count()
        );
    }
}
