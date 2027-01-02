//! PRO-11: GraphQL SDL (schema definition language) parser.
//!
//! Supports common SDL documents (type / interface / input / enum / union /
//! scalar / schema / directive definitions and `extend` forms) and converts
//! them into the same [`GraphqlSchema`] model used by introspection, so field
//! hints and the schema browser work without a live endpoint.

use crate::graphql::{GraphqlSchema, GraphqlSchemaField, GraphqlSchemaType};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
enum TokenKind {
    Name(String),
    String(String),
    Number(String),
    Punct(char),
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokenKind,
    line: usize,
    col: usize,
}

fn lex(source: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = source.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let bump = |i: &mut usize, line: &mut usize, col: &mut usize, chars: &[char]| {
        let ch = chars[*i];
        *i += 1;
        if ch == '\n' {
            *line += 1;
            *col = 1;
        } else {
            *col += 1;
        }
    };
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\u{feff}' {
            bump(&mut i, &mut line, &mut col, &chars);
            continue;
        }
        if ch.is_whitespace() || ch == ',' {
            bump(&mut i, &mut line, &mut col, &chars);
            continue;
        }
        if ch == '#' {
            while i < chars.len() && chars[i] != '\n' {
                bump(&mut i, &mut line, &mut col, &chars);
            }
            continue;
        }
        let start_line = line;
        let start_col = col;
        if ch == '"' {
            if i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"' {
                // Block string.
                bump(&mut i, &mut line, &mut col, &chars);
                bump(&mut i, &mut line, &mut col, &chars);
                bump(&mut i, &mut line, &mut col, &chars);
                let mut text = String::new();
                let mut closed = false;
                while i < chars.len() {
                    if i + 2 < chars.len()
                        && chars[i] == '"'
                        && chars[i + 1] == '"'
                        && chars[i + 2] == '"'
                    {
                        bump(&mut i, &mut line, &mut col, &chars);
                        bump(&mut i, &mut line, &mut col, &chars);
                        bump(&mut i, &mut line, &mut col, &chars);
                        closed = true;
                        break;
                    }
                    if chars[i] == '\\'
                        && i + 3 < chars.len()
                        && chars[i + 1] == '"'
                        && chars[i + 2] == '"'
                        && chars[i + 3] == '"'
                    {
                        text.push('"');
                        text.push('"');
                        text.push('"');
                        for _ in 0..4 {
                            bump(&mut i, &mut line, &mut col, &chars);
                        }
                        continue;
                    }
                    text.push(chars[i]);
                    bump(&mut i, &mut line, &mut col, &chars);
                }
                if !closed {
                    return Err(format!(
                        "GraphQL SDL 词法错误：第 {start_line} 行第 {start_col} 列（块字符串未闭合）"
                    ));
                }
                let text = text.trim_matches('\n').trim().to_string();
                tokens.push(Token {
                    kind: TokenKind::String(text),
                    line: start_line,
                    col: start_col,
                });
            } else {
                bump(&mut i, &mut line, &mut col, &chars);
                let mut text = String::new();
                let mut closed = false;
                while i < chars.len() {
                    let c = chars[i];
                    if c == '"' {
                        bump(&mut i, &mut line, &mut col, &chars);
                        closed = true;
                        break;
                    }
                    if c == '\\' {
                        bump(&mut i, &mut line, &mut col, &chars);
                        if i >= chars.len() {
                            break;
                        }
                        let esc = chars[i];
                        bump(&mut i, &mut line, &mut col, &chars);
                        match esc {
                            'n' => text.push('\n'),
                            'r' => text.push('\r'),
                            't' => text.push('\t'),
                            'b' => text.push('\u{0008}'),
                            'f' => text.push('\u{000c}'),
                            '/' => text.push('/'),
                            '\\' => text.push('\\'),
                            '"' => text.push('"'),
                            'u' => {
                                let hex: String = chars
                                    .get(i..i + 4)
                                    .map(|slice| slice.iter().collect())
                                    .unwrap_or_default();
                                if hex.len() == 4 {
                                    if let Ok(code) = u32::from_str_radix(&hex, 16) {
                                        if let Some(ch) = char::from_u32(code) {
                                            text.push(ch);
                                        }
                                        for _ in 0..4 {
                                            bump(&mut i, &mut line, &mut col, &chars);
                                        }
                                    }
                                }
                            }
                            other => text.push(other),
                        }
                        continue;
                    }
                    if c == '\n' {
                        return Err(format!(
                            "GraphQL SDL 词法错误：第 {start_line} 行第 {start_col} 列（字符串未闭合）"
                        ));
                    }
                    text.push(c);
                    bump(&mut i, &mut line, &mut col, &chars);
                }
                if !closed {
                    return Err(format!(
                        "GraphQL SDL 词法错误：第 {start_line} 行第 {start_col} 列（字符串未闭合）"
                    ));
                }
                tokens.push(Token {
                    kind: TokenKind::String(text),
                    line: start_line,
                    col: start_col,
                });
            }
            continue;
        }
        if ch == '_' || ch.is_ascii_alphabetic() {
            let mut name = String::new();
            while i < chars.len()
                && (chars[i] == '_' || chars[i].is_ascii_alphanumeric())
            {
                name.push(chars[i]);
                bump(&mut i, &mut line, &mut col, &chars);
            }
            tokens.push(Token {
                kind: TokenKind::Name(name),
                line: start_line,
                col: start_col,
            });
            continue;
        }
        if ch == '-' || ch.is_ascii_digit() {
            let mut number = String::new();
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || matches!(chars[i], '-' | '+' | '.' | 'e' | 'E'))
            {
                number.push(chars[i]);
                bump(&mut i, &mut line, &mut col, &chars);
            }
            tokens.push(Token {
                kind: TokenKind::Number(number),
                line: start_line,
                col: start_col,
            });
            continue;
        }
        if matches!(ch, '!' | '$' | '&' | '(' | ')' | ':' | '=' | '@' | '[' | ']' | '{' | '}' | '|') {
            bump(&mut i, &mut line, &mut col, &chars);
            tokens.push(Token {
                kind: TokenKind::Punct(ch),
                line: start_line,
                col: start_col,
            });
            continue;
        }
        if ch == '.' && i + 2 < chars.len() && chars[i + 1] == '.' && chars[i + 2] == '.' {
            // Spread is invalid in SDL, but emit a readable error.
            return Err(format!(
                "GraphQL SDL 词法错误：第 {start_line} 行第 {start_col} 列（SDL 中不支持 `...`）"
            ));
        }
        return Err(format!(
            "GraphQL SDL 词法错误：第 {start_line} 行第 {start_col} 列（意外字符 `{ch}`）"
        ));
    }
    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
        col,
    });
    Ok(tokens)
}

#[derive(Clone, Debug, PartialEq)]
enum DirectiveValue {
    String(String),
    Int(String),
    Float(String),
    Bool(bool),
    Null,
    Enum(String),
    List(Vec<DirectiveValue>),
    Object(Vec<(String, DirectiveValue)>),
}

#[derive(Clone, Debug)]
struct DirectiveArgDef {
    name: String,
    type_text: String,
    has_default: bool,
}

#[derive(Clone, Debug)]
struct DirectiveDef {
    name: String,
    args: Vec<DirectiveArgDef>,
    repeatable: bool,
    locations: Vec<String>,
    line: usize,
    col: usize,
}

#[derive(Clone, Debug)]
struct DirectiveUse {
    name: String,
    args: Vec<(String, DirectiveValue)>,
    location: &'static str,
    node_id: usize,
    line: usize,
    col: usize,
}

#[derive(Clone, Debug)]
struct PendingDefaultValue {
    label: String,
    type_text: String,
    value: DirectiveValue,
    line: usize,
    col: usize,
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    directive_defs: Vec<DirectiveDef>,
    directive_uses: Vec<DirectiveUse>,
    next_directive_node: usize,
    /// Position of the current definition's name (for schema validation errors).
    current_definition_pos: (usize, usize),
    /// First declaration position of each named type.
    type_positions: BTreeMap<String, (usize, usize)>,
    /// Default values collected from field args / input fields / directive args.
    default_values: Vec<PendingDefaultValue>,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        token
    }

    fn error(&self, message: impl Into<String>) -> String {
        let token = self.peek();
        format!(
            "GraphQL SDL 解析错误：第 {} 行第 {} 列（{}）",
            token.line,
            token.col,
            message.into()
        )
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn peek_name(&self) -> Option<&str> {
        match &self.peek().kind {
            TokenKind::Name(name) => Some(name.as_str()),
            _ => None,
        }
    }

    fn peek_punct(&self, ch: char) -> bool {
        matches!(self.peek().kind, TokenKind::Punct(p) if p == ch)
    }

    fn consume_punct(&mut self, ch: char) -> bool {
        if self.peek_punct(ch) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, ch: char) -> Result<(), String> {
        if self.consume_punct(ch) {
            Ok(())
        } else {
            Err(self.error(format!("期望 `{ch}`")))
        }
    }

    fn expect_name(&mut self) -> Result<String, String> {
        match self.peek().kind.clone() {
            TokenKind::Name(name) => {
                self.advance();
                Ok(name)
            }
            _ => Err(self.error("期望标识符")),
        }
    }

    fn parse_description(&mut self) -> String {
        if let TokenKind::String(text) = self.peek().kind.clone() {
            self.advance();
            text
        } else {
            String::new()
        }
    }

    fn error_at(&self, line: usize, col: usize, message: impl Into<String>) -> String {
        format!(
            "GraphQL SDL 解析错误：第 {line} 行第 {col} 列（{}）",
            message.into()
        )
    }

    fn parse_directive_value(&mut self) -> Result<DirectiveValue, String> {
        match self.peek().kind.clone() {
            TokenKind::String(text) => {
                self.advance();
                Ok(DirectiveValue::String(text))
            }
            TokenKind::Number(raw) => {
                self.advance();
                if raw.contains('.') || raw.contains('e') || raw.contains('E') {
                    Ok(DirectiveValue::Float(raw))
                } else {
                    Ok(DirectiveValue::Int(raw))
                }
            }
            TokenKind::Name(name) => {
                self.advance();
                match name.as_str() {
                    "true" => Ok(DirectiveValue::Bool(true)),
                    "false" => Ok(DirectiveValue::Bool(false)),
                    "null" => Ok(DirectiveValue::Null),
                    _ => Ok(DirectiveValue::Enum(name)),
                }
            }
            TokenKind::Punct('[') => {
                self.advance();
                let mut items = Vec::new();
                while !self.consume_punct(']') {
                    if self.is_eof() {
                        return Err(self.error("指令参数列表值未闭合"));
                    }
                    items.push(self.parse_directive_value()?);
                }
                Ok(DirectiveValue::List(items))
            }
            TokenKind::Punct('{') => {
                self.advance();
                let mut fields = Vec::new();
                while !self.consume_punct('}') {
                    if self.is_eof() {
                        return Err(self.error("指令参数对象值未闭合"));
                    }
                    let name = self.expect_name()?;
                    self.expect_punct(':')?;
                    let value = self.parse_directive_value()?;
                    fields.push((name, value));
                }
                Ok(DirectiveValue::Object(fields))
            }
            TokenKind::Punct('$') => Err(self.error("SDL 值中不允许使用变量 `$`")),
            _ => Err(self.error("期望指令参数值")),
        }
    }

    fn parse_default_value(&mut self, label: String, type_text: &str) -> Result<(), String> {
        let token = self.peek().clone();
        let value = self.parse_directive_value()?;
        self.default_values.push(PendingDefaultValue {
            label,
            type_text: type_text.to_string(),
            value,
            line: token.line,
            col: token.col,
        });
        Ok(())
    }

    /// Parse zero or more `@directive(args)` usages at `location`, recording
    /// them for post-parse validation against directive definitions.
    fn parse_directives(&mut self, location: &'static str) -> Result<(), String> {
        let node_id = self.next_directive_node;
        self.next_directive_node += 1;
        while self.peek_punct('@') {
            let at = self.advance();
            let name = self.expect_name()?;
            let mut args = Vec::new();
            if self.consume_punct('(') {
                while !self.consume_punct(')') {
                    if self.is_eof() {
                        return Err(self.error("指令参数列表未闭合"));
                    }
                    let arg_name = self.expect_name()?;
                    self.expect_punct(':')?;
                    let value = self.parse_directive_value()?;
                    args.push((arg_name, value));
                }
            }
            self.directive_uses.push(DirectiveUse {
                name,
                args,
                location,
                node_id,
                line: at.line,
                col: at.col,
            });
        }
        Ok(())
    }

    fn parse_type_ref(&mut self) -> Result<String, String> {
        let mut text = if self.consume_punct('[') {
            let inner = self.parse_type_ref()?;
            self.expect_punct(']')?;
            format!("[{inner}]")
        } else {
            self.expect_name()?
        };
        if self.consume_punct('!') {
            text.push('!');
        }
        Ok(text)
    }

    fn parse_argument_definitions(
        &mut self,
        field_name: &str,
    ) -> Result<(String, Vec<GraphqlSchemaField>), String> {
        self.expect_punct('(')?;
        let mut labels = Vec::new();
        let mut defs = Vec::new();
        while !self.consume_punct(')') {
            if self.is_eof() {
                return Err(self.error("参数列表未闭合"));
            }
            // Argument descriptions are not displayed by introspection hints.
            let _description = self.parse_description();
            let name = self.expect_name()?;
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            let has_default = if self.consume_punct('=') {
                self.parse_default_value(
                    format!("字段 `{field_name}` 参数 `{name}`"),
                    &type_text,
                )?;
                true
            } else {
                false
            };
            self.parse_directives("ARGUMENT_DEFINITION")?;
            labels.push(format!("{name}: {type_text}"));
            defs.push(GraphqlSchemaField {
                name,
                description: String::new(),
                type_text,
                args_text: String::new(),
                args: Vec::new(),
                has_default,
            });
        }
        Ok((labels.join(", "), defs))
    }

    fn parse_fields(&mut self) -> Result<Vec<GraphqlSchemaField>, String> {
        self.expect_punct('{')?;
        let mut fields = Vec::new();
        while !self.consume_punct('}') {
            if self.is_eof() {
                return Err(self.error("字段列表未闭合"));
            }
            let description = self.parse_description();
            let name = self.expect_name()?;
            let (args_text, args) = if self.peek_punct('(') {
                self.parse_argument_definitions(&name)?
            } else {
                (String::new(), Vec::new())
            };
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            self.parse_directives("FIELD_DEFINITION")?;
            fields.push(GraphqlSchemaField {
                name,
                description,
                type_text,
                args_text,
                args,
                has_default: false,
            });
        }
        Ok(fields)
    }

    fn parse_input_fields(
        &mut self,
        type_name: &str,
    ) -> Result<Vec<GraphqlSchemaField>, String> {
        self.expect_punct('{')?;
        let mut fields = Vec::new();
        while !self.consume_punct('}') {
            if self.is_eof() {
                return Err(self.error("输入类型字段列表未闭合"));
            }
            let description = self.parse_description();
            let name = self.expect_name()?;
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            let has_default = if self.consume_punct('=') {
                self.parse_default_value(
                    format!("输入字段 `{type_name}.{name}`"),
                    &type_text,
                )?;
                true
            } else {
                false
            };
            self.parse_directives("INPUT_FIELD_DEFINITION")?;
            fields.push(GraphqlSchemaField {
                name,
                description,
                type_text,
                args_text: String::new(),
                args: Vec::new(),
                has_default,
            });
        }
        Ok(fields)
    }

    fn parse_enum_values(&mut self) -> Result<Vec<GraphqlSchemaField>, String> {
        self.expect_punct('{')?;
        let mut values = Vec::new();
        while !self.consume_punct('}') {
            if self.is_eof() {
                return Err(self.error("枚举值列表未闭合"));
            }
            let description = self.parse_description();
            let name = self.expect_name()?;
            self.parse_directives("ENUM_VALUE")?;
            values.push(GraphqlSchemaField {
                name,
                description,
                type_text: "enum".into(),
                args_text: String::new(),
                args: Vec::new(),
                has_default: false,
            });
        }
        Ok(values)
    }

    fn parse_implements(&mut self) -> Result<Vec<String>, String> {
        let mut interfaces = Vec::new();
        if self.peek_name() == Some("implements") {
            self.advance();
            self.consume_punct('&');
            interfaces.push(self.expect_name()?);
            while self.consume_punct('&') {
                interfaces.push(self.expect_name()?);
            }
        }
        Ok(interfaces)
    }

    fn parse_directive_arg_defs(&mut self, directive_name: &str) -> Result<Vec<DirectiveArgDef>, String> {
        self.expect_punct('(')?;
        let mut args = Vec::new();
        while !self.consume_punct(')') {
            if self.is_eof() {
                return Err(self.error("指令参数定义列表未闭合"));
            }
            let _description = self.parse_description();
            let name = self.expect_name()?;
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            let has_default = if self.consume_punct('=') {
                self.parse_default_value(
                    format!("指令 `@{directive_name}` 参数 `{name}`"),
                    &type_text,
                )?;
                true
            } else {
                false
            };
            self.parse_directives("ARGUMENT_DEFINITION")?;
            args.push(DirectiveArgDef {
                name,
                type_text,
                has_default,
            });
        }
        Ok(args)
    }

    fn parse_directive_definition(&mut self) -> Result<(), String> {
        let at = self.peek().clone();
        self.expect_punct('@')?;
        let name = self.expect_name()?;
        let args = if self.peek_punct('(') {
            self.parse_directive_arg_defs(&name)?
        } else {
            Vec::new()
        };
        let repeatable = if self.peek_name() == Some("repeatable") {
            self.advance();
            true
        } else {
            false
        };
        let on = self.expect_name()?;
        if on != "on" {
            return Err(self.error("directive 定义缺少 `on`"));
        }
        let mut locations = vec![self.expect_name()?];
        while self.consume_punct('|') {
            locations.push(self.expect_name()?);
        }
        let mut seen_locations: Vec<&str> = Vec::new();
        for location in &locations {
            if seen_locations.contains(&location.as_str()) {
                return Err(self.error(format!(
                    "指令 `@{name}` 重复声明位置 `{location}`"
                )));
            }
            seen_locations.push(location.as_str());
        }
        self.directive_defs.push(DirectiveDef {
            name,
            args,
            repeatable,
            locations,
            line: at.line,
            col: at.col,
        });
        Ok(())
    }

    fn builtin_directives() -> Vec<DirectiveDef> {
        crate::graphql::builtin_graphql_directives()
            .into_iter()
            .map(|def| DirectiveDef {
                name: def.name,
                args: def
                    .args
                    .into_iter()
                    .map(|arg| DirectiveArgDef {
                        name: arg.name,
                        type_text: arg.type_text,
                        has_default: arg.has_default,
                    })
                    .collect(),
                repeatable: def.repeatable,
                locations: def.locations,
                line: 0,
                col: 0,
            })
            .collect()
    }

    fn named_type_of(type_text: &str) -> &str {
        let mut ty = type_text.trim();
        loop {
            if let Some(inner) = ty.strip_suffix('!') {
                ty = inner.trim();
            } else if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                ty = inner.trim();
            } else {
                return ty;
            }
        }
    }

    fn type_known(schema: &GraphqlSchema, type_text: &str) -> bool {
        let name = Self::named_type_of(type_text);
        matches!(name, "Int" | "Float" | "String" | "Boolean" | "ID")
            || schema.types.iter().any(|t| t.name == name)
    }

    fn input_type_known(schema: &GraphqlSchema, type_text: &str) -> bool {
        let name = Self::named_type_of(type_text);
        if matches!(name, "Int" | "Float" | "String" | "Boolean" | "ID") {
            return true;
        }
        schema.types.iter().any(|ty| {
            ty.name == name
                && matches!(ty.kind.as_str(), "SCALAR" | "ENUM" | "INPUT_OBJECT")
        })
    }

    fn output_type_known(schema: &GraphqlSchema, type_text: &str) -> bool {
        let name = Self::named_type_of(type_text);
        if matches!(name, "Int" | "Float" | "String" | "Boolean" | "ID") {
            return true;
        }
        schema.types.iter().any(|ty| {
            ty.name == name
                && matches!(
                    ty.kind.as_str(),
                    "SCALAR" | "ENUM" | "OBJECT" | "INTERFACE" | "UNION"
                )
        })
    }

    /// Whether an implementing field's output type is a valid subtype of the
    /// interface field's output type (covariant non-null wrappers and list
    /// element types; leaf named types must match exactly).
    fn output_type_is_subtype(implementor: &str, interface: &str) -> bool {
        let implementor = implementor.trim();
        let interface = interface.trim();
        if let Some(interface_inner) = interface.strip_suffix('!') {
            let Some(implementor_inner) = implementor.strip_suffix('!') else {
                return false;
            };
            return Self::output_type_is_subtype(implementor_inner, interface_inner);
        }
        if let Some(implementor_inner) = implementor.strip_suffix('!') {
            return Self::output_type_is_subtype(implementor_inner, interface);
        }
        let implementor_list = implementor
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'));
        let interface_list = interface
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'));
        match (implementor_list, interface_list) {
            (Some(implementor_inner), Some(interface_inner)) => {
                Self::output_type_is_subtype(implementor_inner, interface_inner)
            }
            (None, None) => implementor == interface,
            _ => false,
        }
    }

    fn type_position(&self, name: &str) -> (usize, usize) {
        self.type_positions
            .get(name)
            .copied()
            .unwrap_or((1, 1))
    }

    fn validate_schema_type_cycle(
        &self,
        schema: &GraphqlSchema,
        name: &str,
        stack: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if done.contains(name) {
            return Ok(());
        }
        let Some(ty) = schema
            .types
            .iter()
            .find(|ty| ty.name == name && ty.kind == "INPUT_OBJECT")
        else {
            return Ok(());
        };
        for field in &ty.fields {
            let trimmed = field.type_text.trim();
            let Some(inner) = trimmed.strip_suffix('!') else {
                continue;
            };
            let inner = inner.trim();
            if inner.starts_with('[') || inner.ends_with(']') {
                continue;
            }
            let Some(next) = schema
                .types
                .iter()
                .find(|candidate| {
                    candidate.name == inner && candidate.kind == "INPUT_OBJECT"
                })
                .map(|candidate| candidate.name.as_str())
            else {
                continue;
            };
            if let Some(start) = stack.iter().position(|item| item == next) {
                let mut chain: Vec<String> = stack[start..].to_vec();
                chain.push(next.to_string());
                let first = chain[0].clone();
                let (line, col) = self.type_position(&first);
                return Err(self.error_at(
                    line,
                    col,
                    format!(
                        "输入对象 `{first}` 存在非空循环引用：{}",
                        chain.join(" -> ")
                    ),
                ));
            }
            stack.push(next.to_string());
            self.validate_schema_type_cycle(schema, next, stack, done)?;
            stack.pop();
        }
        done.insert(name.to_string());
        Ok(())
    }

    fn validate_schema_types(&self, schema: &GraphqlSchema) -> Result<(), String> {
        for (label, root) in [
            ("查询", schema.query_type.as_deref()),
            ("变更", schema.mutation_type.as_deref()),
            ("订阅", schema.subscription_type.as_deref()),
        ] {
            let Some(root) = root else {
                continue;
            };
            let (line, col) = self.type_position(root);
            match schema.types.iter().find(|ty| ty.name == root) {
                Some(ty) if ty.kind == "OBJECT" => {}
                Some(ty) => {
                    return Err(self.error_at(
                        line,
                        col,
                        format!(
                            "Schema {label}根类型 `{root}` 必须是对象类型（实际 {}）",
                            ty.kind
                        ),
                    ));
                }
                None => {
                    return Err(self.error_at(
                        1,
                        1,
                        format!("Schema {label}根类型 `{root}` 未定义"),
                    ));
                }
            }
        }

        for ty in &schema.types {
            let (line, col) = self.type_position(&ty.name);
            let fail = |message: String| self.error_at(line, col, message);
            match ty.kind.as_str() {
                "OBJECT" | "INTERFACE" => {
                    let mut seen_interfaces = BTreeSet::new();
                    for interface in &ty.interfaces {
                        if !seen_interfaces.insert(interface.as_str()) {
                            return Err(fail(format!(
                                "类型 `{}` 重复实现接口 `{interface}`",
                                ty.name
                            )));
                        }
                        match schema
                            .types
                            .iter()
                            .find(|candidate| candidate.name == *interface)
                        {
                            Some(candidate) if candidate.kind == "INTERFACE" => {}
                            Some(candidate) => {
                                return Err(fail(format!(
                                    "类型 `{}` 实现的 `{interface}` 不是接口类型（实际 {}）",
                                    ty.name, candidate.kind
                                )));
                            }
                            None => {
                                return Err(fail(format!(
                                    "类型 `{}` 实现了未知接口 `{interface}`",
                                    ty.name
                                )));
                            }
                        }
                    }
                    let mut seen_fields = BTreeSet::new();
                    for field in &ty.fields {
                        if !seen_fields.insert(field.name.as_str()) {
                            return Err(fail(format!(
                                "类型 `{}` 字段 `{}` 重复定义",
                                ty.name, field.name
                            )));
                        }
                        let named = Self::named_type_of(&field.type_text);
                        if !Self::type_known(schema, &field.type_text) {
                            return Err(fail(format!(
                                "类型 `{}` 字段 `{}` 引用了未知类型 `{named}`",
                                ty.name, field.name
                            )));
                        }
                        if !Self::output_type_known(schema, &field.type_text) {
                            return Err(fail(format!(
                                "类型 `{}` 字段 `{}` 的类型 `{}` 不能作为输出类型",
                                ty.name, field.name, field.type_text
                            )));
                        }
                        let mut seen_args = BTreeSet::new();
                        for arg in &field.args {
                            if !seen_args.insert(arg.name.as_str()) {
                                return Err(fail(format!(
                                    "类型 `{}` 字段 `{}` 参数 `{}` 重复定义",
                                    ty.name, field.name, arg.name
                                )));
                            }
                            let arg_type = Self::named_type_of(&arg.type_text);
                            if !Self::type_known(schema, &arg.type_text) {
                                return Err(fail(format!(
                                    "类型 `{}` 字段 `{}` 参数 `{}` 引用了未知类型 `{arg_type}`",
                                    ty.name, field.name, arg.name
                                )));
                            }
                            if !Self::input_type_known(schema, &arg.type_text) {
                                return Err(fail(format!(
                                    "类型 `{}` 字段 `{}` 参数 `{}` 的类型 `{}` 不能作为参数类型（必须是输入类型）",
                                    ty.name, field.name, arg.name, arg.type_text
                                )));
                            }
                        }
                    }
                    for interface_name in &ty.interfaces {
                        let Some(interface_ty) = schema
                            .types
                            .iter()
                            .find(|candidate| candidate.name == *interface_name)
                        else {
                            continue;
                        };
                        for interface_field in &interface_ty.fields {
                            let Some(field) = ty
                                .fields
                                .iter()
                                .find(|field| field.name == interface_field.name)
                            else {
                                return Err(fail(format!(
                                    "类型 `{}` 实现接口 `{}` 缺少字段 `{}`",
                                    ty.name, interface_ty.name, interface_field.name
                                )));
                            };
                            if !Self::output_type_is_subtype(
                                &field.type_text,
                                &interface_field.type_text,
                            ) {
                                return Err(fail(format!(
                                    "类型 `{}` 字段 `{}` 与接口 `{}` 同名字段类型不兼容（接口 {}，实际 {}）",
                                    ty.name,
                                    interface_field.name,
                                    interface_ty.name,
                                    interface_field.type_text,
                                    field.type_text
                                )));
                            }
                            for interface_arg in &interface_field.args {
                                let Some(arg) = field
                                    .args
                                    .iter()
                                    .find(|arg| arg.name == interface_arg.name)
                                else {
                                    return Err(fail(format!(
                                        "类型 `{}` 字段 `{}` 实现接口 `{}` 时缺少参数 `{}`",
                                        ty.name,
                                        field.name,
                                        interface_ty.name,
                                        interface_arg.name
                                    )));
                                };
                                if arg.type_text.trim() != interface_arg.type_text.trim() {
                                    return Err(fail(format!(
                                        "类型 `{}` 字段 `{}` 参数 `{}` 与接口 `{}` 类型不兼容（接口 {}，实际 {}）",
                                        ty.name,
                                        field.name,
                                        arg.name,
                                        interface_ty.name,
                                        interface_arg.type_text,
                                        arg.type_text
                                    )));
                                }
                            }
                            for arg in &field.args {
                                if interface_field
                                    .args
                                    .iter()
                                    .any(|interface_arg| interface_arg.name == arg.name)
                                {
                                    continue;
                                }
                                let required = arg.type_text.trim().ends_with('!')
                                    && !arg.has_default;
                                if required {
                                    return Err(fail(format!(
                                        "类型 `{}` 字段 `{}` 新增参数 `{}` 必须为可空或带默认值（实现接口 `{}`）",
                                        ty.name, field.name, arg.name, interface_ty.name
                                    )));
                                }
                            }
                        }
                    }
                }
                "INPUT_OBJECT" => {
                    let mut seen_fields = BTreeSet::new();
                    for field in &ty.fields {
                        if !seen_fields.insert(field.name.as_str()) {
                            return Err(fail(format!(
                                "输入类型 `{}` 字段 `{}` 重复定义",
                                ty.name, field.name
                            )));
                        }
                        let named = Self::named_type_of(&field.type_text);
                        if !Self::type_known(schema, &field.type_text) {
                            return Err(fail(format!(
                                "输入类型 `{}` 字段 `{}` 引用了未知类型 `{named}`",
                                ty.name, field.name
                            )));
                        }
                        if !Self::input_type_known(schema, &field.type_text) {
                            return Err(fail(format!(
                                "输入类型 `{}` 字段 `{}` 的类型 `{}` 不能作为输入字段类型（必须是输入类型）",
                                ty.name, field.name, field.type_text
                            )));
                        }
                        if ty.is_one_of {
                            if field.type_text.trim().ends_with('!') {
                                return Err(fail(format!(
                                    "@oneOf 输入对象 `{}` 字段 `{}` 必须为可空类型（当前 `{}`）",
                                    ty.name, field.name, field.type_text
                                )));
                            }
                            if field.has_default {
                                return Err(fail(format!(
                                    "@oneOf 输入对象 `{}` 字段 `{}` 不能有默认值",
                                    ty.name, field.name
                                )));
                            }
                        }
                    }
                }
                "ENUM" => {
                    let mut seen_values = BTreeSet::new();
                    for value in &ty.fields {
                        if !seen_values.insert(value.name.as_str()) {
                            return Err(fail(format!(
                                "枚举 `{}` 值 `{}` 重复定义",
                                ty.name, value.name
                            )));
                        }
                    }
                }
                "UNION" => {
                    let mut seen_members = BTreeSet::new();
                    for member in &ty.possible_types {
                        if !seen_members.insert(member.as_str()) {
                            return Err(fail(format!(
                                "联合类型 `{}` 成员 `{member}` 重复定义",
                                ty.name
                            )));
                        }
                        match schema.types.iter().find(|candidate| candidate.name == *member) {
                            Some(candidate) if candidate.kind == "OBJECT" => {}
                            Some(candidate) => {
                                return Err(fail(format!(
                                    "联合类型 `{}` 成员 `{member}` 必须是对象类型（实际 {}）",
                                    ty.name, candidate.kind
                                )));
                            }
                            None => {
                                return Err(fail(format!(
                                    "联合类型 `{}` 引用了未知类型 `{member}`",
                                    ty.name
                                )));
                            }
                        }
                    }
                }
                "SCALAR" => {}
                other => {
                    return Err(fail(format!("类型 `{}` 的类型种类 `{other}` 无效", ty.name)));
                }
            }
        }

        let mut done = BTreeSet::new();
        for ty in &schema.types {
            if ty.kind != "INPUT_OBJECT" || done.contains(&ty.name) {
                continue;
            }
            let mut stack = vec![ty.name.clone()];
            self.validate_schema_type_cycle(schema, &ty.name, &mut stack, &mut done)?;
        }
        Ok(())
    }

    fn validate_directive_value(
        &self,
        type_text: &str,
        value: &DirectiveValue,
        schema: &GraphqlSchema,
    ) -> Result<(), String> {
        let ty = type_text.trim();
        if let Some(inner) = ty.strip_suffix('!') {
            if matches!(value, DirectiveValue::Null) {
                return Err(format!("类型 `{ty}` 非空，不能为 null"));
            }
            return self.validate_directive_value(inner, value, schema);
        }
        if matches!(value, DirectiveValue::Null) {
            return Ok(());
        }
        if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            return match value {
                DirectiveValue::List(items) => {
                    for (index, item) in items.iter().enumerate() {
                        self.validate_directive_value(inner, item, schema)
                            .map_err(|err| format!("第 {} 项：{err}", index + 1))?;
                    }
                    Ok(())
                }
                _ => Err(format!("期望 `{ty}` 列表值")),
            };
        }
        match ty {
            "Int" => match value {
                DirectiveValue::Int(raw) if raw.parse::<i64>().is_ok() => Ok(()),
                DirectiveValue::Int(raw) => Err(format!("`{raw}` 不是合法 Int")),
                _ => Err("期望 Int 整数字面量".into()),
            },
            "Float" => match value {
                DirectiveValue::Int(raw) | DirectiveValue::Float(raw)
                    if raw.parse::<f64>().is_ok() =>
                {
                    Ok(())
                }
                DirectiveValue::Int(raw) | DirectiveValue::Float(raw) => {
                    Err(format!("`{raw}` 不是合法 Float"))
                }
                _ => Err("期望 Float 数值字面量".into()),
            },
            "String" => match value {
                DirectiveValue::String(_) => Ok(()),
                _ => Err("期望字符串字面量".into()),
            },
            "Boolean" => match value {
                DirectiveValue::Bool(_) => Ok(()),
                _ => Err("期望布尔值 true / false".into()),
            },
            "ID" => match value {
                DirectiveValue::String(_) | DirectiveValue::Int(_) => Ok(()),
                _ => Err("期望 ID（字符串或整数）字面量".into()),
            },
            other => {
                let Some(schema_type) = schema.types.iter().find(|t| t.name == other) else {
                    return Err(format!("未知输入类型 `{other}`"));
                };
                match schema_type.kind.as_str() {
                    "ENUM" => match value {
                        DirectiveValue::Enum(name) => {
                            if schema_type.fields.iter().any(|field| field.name == *name) {
                                Ok(())
                            } else {
                                Err(format!("枚举 `{other}` 不存在值 `{name}`"))
                            }
                        }
                        _ => Err(format!("期望枚举 `{other}` 的值")),
                    },
                    "INPUT_OBJECT" => match value {
                        DirectiveValue::Object(fields) => {
                            let mut seen: Vec<&str> = Vec::new();
                            for (field_name, field_value) in fields {
                                if seen.contains(&field_name.as_str()) {
                                    return Err(format!("输入对象 `{other}` 字段 `{field_name}` 重复"));
                                }
                                seen.push(field_name);
                                let Some(field_def) = schema_type
                                    .fields
                                    .iter()
                                    .find(|field| field.name == *field_name)
                                else {
                                    return Err(format!(
                                        "输入对象 `{other}` 不存在字段 `{field_name}`"
                                    ));
                                };
                                self.validate_directive_value(
                                    &field_def.type_text,
                                    field_value,
                                    schema,
                                )
                                .map_err(|err| {
                                    format!("字段 `{field_name}`：{err}")
                                })?;
                            }
                            for field_def in &schema_type.fields {
                                let required = field_def.type_text.trim().ends_with('!')
                                    && !field_def.has_default;
                                if required
                                    && !fields.iter().any(|(name, _)| name == &field_def.name)
                                {
                                    return Err(format!(
                                        "输入对象 `{other}` 缺少必填字段 `{}`（类型 {}）",
                                        field_def.name, field_def.type_text
                                    ));
                                }
                            }
                            if schema_type.is_one_of {
                                if fields.len() != 1 {
                                    return Err(format!(
                                        "oneOf 输入对象 `{other}` 必须且只能提供一个字段（实际 {} 个）",
                                        fields.len()
                                    ));
                                }
                                if matches!(fields[0].1, DirectiveValue::Null) {
                                    return Err(format!(
                                        "oneOf 输入对象 `{other}` 字段 `{}` 不能为 null",
                                        fields[0].0
                                    ));
                                }
                            }
                            Ok(())
                        }
                        _ => Err(format!("期望输入对象 `{other}` 值 {{ ... }}")),
                    },
                    "SCALAR" => Ok(()),
                    _ => Err(format!("类型 `{other}` 不能作为指令参数类型")),
                }
            }
        }
    }

    fn validate_default_values(&self, schema: &GraphqlSchema) -> Result<(), String> {
        for item in &self.default_values {
            self.validate_directive_value(&item.type_text, &item.value, schema)
                .map_err(|err| {
                    self.error_at(
                        item.line,
                        item.col,
                        format!(
                            "{} 的默认值类型不匹配（类型 {}）：{err}",
                            item.label, item.type_text
                        ),
                    )
                })?;
        }
        Ok(())
    }

    fn validate_directives(&self, schema: &GraphqlSchema) -> Result<(), String> {
        const KNOWN_LOCATIONS: &[&str] = &[
            "QUERY",
            "MUTATION",
            "SUBSCRIPTION",
            "FIELD",
            "FRAGMENT_DEFINITION",
            "FRAGMENT_SPREAD",
            "INLINE_FRAGMENT",
            "VARIABLE_DEFINITION",
            "SCHEMA",
            "SCALAR",
            "OBJECT",
            "FIELD_DEFINITION",
            "ARGUMENT_DEFINITION",
            "INTERFACE",
            "UNION",
            "ENUM",
            "ENUM_VALUE",
            "INPUT_OBJECT",
            "INPUT_FIELD_DEFINITION",
        ];
        let mut defs = Self::builtin_directives();
        for def in &self.directive_defs {
            if defs.iter().any(|existing| existing.name == def.name) {
                return Err(self.error_at(
                    def.line,
                    def.col,
                    format!("重复定义指令 `@{}`", def.name),
                ));
            }
            let mut seen_args: Vec<&str> = Vec::new();
            for arg in &def.args {
                if seen_args.contains(&arg.name.as_str()) {
                    return Err(self.error_at(
                        def.line,
                        def.col,
                        format!("指令 `@{}` 参数 `{}` 重复定义", def.name, arg.name),
                    ));
                }
                seen_args.push(&arg.name);
                if !Self::type_known(schema, &arg.type_text) {
                    return Err(self.error_at(
                        def.line,
                        def.col,
                        format!(
                            "指令 `@{}` 参数 `{}` 引用了未知类型 `{}`",
                            def.name,
                            arg.name,
                            Self::named_type_of(&arg.type_text)
                        ),
                    ));
                }
                if !Self::input_type_known(schema, &arg.type_text) {
                    return Err(self.error_at(
                        def.line,
                        def.col,
                        format!(
                            "指令 `@{}` 参数 `{}` 的类型 `{}` 不能作为指令参数类型",
                            def.name,
                            arg.name,
                            Self::named_type_of(&arg.type_text)
                        ),
                    ));
                }
            }
            for location in &def.locations {
                if !KNOWN_LOCATIONS.contains(&location.as_str()) {
                    return Err(self.error_at(
                        def.line,
                        def.col,
                        format!("指令 `@{}` 使用了未知位置 `{location}`", def.name),
                    ));
                }
            }
            defs.push(def.clone());
        }

        let mut non_repeatable_seen: BTreeMap<(usize, String), usize> = BTreeMap::new();
        for usage in &self.directive_uses {
            let Some(def) = defs.iter().find(|def| def.name == usage.name) else {
                return Err(self.error_at(
                    usage.line,
                    usage.col,
                    format!("未知指令 `@{}`（未定义 directive）", usage.name),
                ));
            };
            if !def.locations.iter().any(|loc| loc == usage.location) {
                return Err(self.error_at(
                    usage.line,
                    usage.col,
                    format!(
                        "指令 `@{}` 不能用于 `{}`（允许位置：{}）",
                        usage.name,
                        usage.location,
                        def.locations.join(" | ")
                    ),
                ));
            }
            if !def.repeatable {
                let count = non_repeatable_seen
                    .entry((usage.node_id, usage.name.clone()))
                    .or_insert(0);
                if *count > 0 {
                    return Err(self.error_at(
                        usage.line,
                        usage.col,
                        format!("指令 `@{}` 未声明 repeatable，同一位置不可重复使用", usage.name),
                    ));
                }
                *count += 1;
            }
            let mut seen_args: Vec<&str> = Vec::new();
            for (arg_name, value) in &usage.args {
                if seen_args.contains(&arg_name.as_str()) {
                    return Err(self.error_at(
                        usage.line,
                        usage.col,
                        format!("指令 `@{}` 参数 `{arg_name}` 重复", usage.name),
                    ));
                }
                seen_args.push(arg_name);
                let Some(arg_def) = def.args.iter().find(|arg| arg.name == *arg_name) else {
                    return Err(self.error_at(
                        usage.line,
                        usage.col,
                        format!("指令 `@{}` 不支持参数 `{arg_name}`", usage.name),
                    ));
                };
                self.validate_directive_value(&arg_def.type_text, value, schema)
                    .map_err(|err| {
                        self.error_at(
                            usage.line,
                            usage.col,
                            format!(
                                "指令 `@{}` 参数 `{arg_name}` 类型不匹配（期望 {}）：{err}",
                                usage.name, arg_def.type_text
                            ),
                        )
                    })?;
            }
            for arg_def in &def.args {
                let required = arg_def.type_text.trim().ends_with('!') && !arg_def.has_default;
                if required && !usage.args.iter().any(|(name, _)| name == &arg_def.name) {
                    return Err(self.error_at(
                        usage.line,
                        usage.col,
                        format!(
                            "指令 `@{}` 缺少必填参数 `{}`（类型 {}）",
                            usage.name, arg_def.name, arg_def.type_text
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    fn upsert_type(
        &mut self,
        schema: &mut GraphqlSchema,
        extend: bool,
        mut ty: GraphqlSchemaType,
    ) -> Result<(), String> {
        if let Some(existing) = schema.types.iter_mut().find(|t| t.name == ty.name) {
            if !extend {
                return Err(self.error(format!("重复定义类型 `{}`", ty.name)));
            }
            if existing.kind != ty.kind {
                let (line, col) = self.current_definition_pos;
                return Err(self.error_at(
                    line,
                    col,
                    format!(
                        "类型 `{}` 已定义为 {}，不能扩展为 {}",
                        ty.name, existing.kind, ty.kind
                    ),
                ));
            }
            existing.fields.append(&mut ty.fields);
            for interface in ty.interfaces {
                if !existing.interfaces.contains(&interface) {
                    existing.interfaces.push(interface);
                }
            }
            for member in ty.possible_types {
                if !existing.possible_types.contains(&member) {
                    existing.possible_types.push(member);
                }
            }
            if existing.description.is_empty() {
                existing.description = ty.description;
            }
            existing.is_one_of = existing.is_one_of || ty.is_one_of;
        } else if extend {
            return Err(self.error(format!("extend 的类型 `{}` 尚未定义", ty.name)));
        } else {
            self.type_positions
                .entry(ty.name.clone())
                .or_insert(self.current_definition_pos);
            schema.types.push(ty);
        }
        Ok(())
    }

    fn parse_document(&mut self) -> Result<GraphqlSchema, String> {
        let mut schema = GraphqlSchema::default();
        let mut explicit_query = None;
        let mut explicit_mutation = None;
        let mut explicit_subscription = None;
        while !self.is_eof() {
            let description = self.parse_description();
            let extend = if self.peek_name() == Some("extend") {
                self.advance();
                true
            } else {
                false
            };
            let keyword = self.expect_name().map_err(|_| {
                self.error("期望类型定义（type / interface / input / enum / union / scalar / schema / directive）")
            })?;
            self.current_definition_pos = {
                let token = self.peek();
                (token.line, token.col)
            };
            match keyword.as_str() {
                "schema" => {
                    self.parse_directives("SCHEMA")?;
                    self.expect_punct('{')?;
                    while !self.consume_punct('}') {
                        if self.is_eof() {
                            return Err(self.error("schema 定义未闭合"));
                        }
                        let op = self.expect_name()?;
                        self.expect_punct(':')?;
                        let type_name = self.expect_name()?;
                        match op.as_str() {
                            "query" => {
                                if explicit_query.is_some() {
                                    return Err(self.error("schema 重复声明 query 根类型"));
                                }
                                explicit_query = Some(type_name);
                            }
                            "mutation" => {
                                if explicit_mutation.is_some() {
                                    return Err(self.error("schema 重复声明 mutation 根类型"));
                                }
                                explicit_mutation = Some(type_name);
                            }
                            "subscription" => {
                                if explicit_subscription.is_some() {
                                    return Err(self.error("schema 重复声明 subscription 根类型"));
                                }
                                explicit_subscription = Some(type_name);
                            }
                            other => {
                                return Err(self.error(format!(
                                    "未知的 schema 根操作 `{other}`"
                                )));
                            }
                        }
                    }
                }
                "type" | "interface" => {
                    let kind = if keyword == "interface" {
                        "INTERFACE"
                    } else {
                        "OBJECT"
                    };
                    let name = self.expect_name()?;
                    let interfaces = self.parse_implements()?;
                    self.parse_directives(kind)?;
                    let fields = self.parse_fields()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: kind.into(),
                            description,
                            fields,
                            interfaces,
                            possible_types: Vec::new(),
                            is_one_of: false,
                        },
                    )?;
                }
                "input" => {
                    let name = self.expect_name()?;
                    let before_uses = self.directive_uses.len();
                    self.parse_directives("INPUT_OBJECT")?;
                    let is_one_of = self.directive_uses[before_uses..]
                        .iter()
                        .any(|usage| usage.name == "oneOf");
                    let fields = self.parse_input_fields(&name)?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "INPUT_OBJECT".into(),
                            description,
                            fields,
                            interfaces: Vec::new(),
                            possible_types: Vec::new(),
                            is_one_of,
                        },
                    )?;
                }
                "enum" => {
                    let name = self.expect_name()?;
                    self.parse_directives("ENUM")?;
                    let fields = self.parse_enum_values()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "ENUM".into(),
                            description,
                            fields,
                            interfaces: Vec::new(),
                            possible_types: Vec::new(),
                            is_one_of: false,
                        },
                    )?;
                }
                "union" => {
                    let name = self.expect_name()?;
                    self.parse_directives("UNION")?;
                    let mut possible_types = Vec::new();
                    if self.consume_punct('=') {
                        self.consume_punct('|');
                        possible_types.push(self.expect_name()?);
                        while self.consume_punct('|') {
                            possible_types.push(self.expect_name()?);
                        }
                    }
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "UNION".into(),
                            description,
                            fields: Vec::new(),
                            interfaces: Vec::new(),
                            possible_types,
                            is_one_of: false,
                        },
                    )?;
                }
                "scalar" => {
                    let name = self.expect_name()?;
                    self.parse_directives("SCALAR")?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "SCALAR".into(),
                            description,
                            fields: Vec::new(),
                            interfaces: Vec::new(),
                            possible_types: Vec::new(),
                            is_one_of: false,
                        },
                    )?;
                }
                "directive" => {
                    if extend {
                        return Err(self.error("directive 定义不能使用 extend"));
                    }
                    self.parse_directive_definition()?;
                }
                other => {
                    return Err(self.error(format!("不支持的定义 `{other}`")));
                }
            }
        }
        if schema.types.is_empty() {
            return Err("GraphQL SDL 中没有类型定义".into());
        }
        let has_type = |name: &str| schema.types.iter().any(|t| t.name == name);
        schema.query_type = explicit_query.or_else(|| has_type("Query").then(|| "Query".into()));
        schema.mutation_type =
            explicit_mutation.or_else(|| has_type("Mutation").then(|| "Mutation".into()));
        schema.subscription_type = explicit_subscription
            .or_else(|| has_type("Subscription").then(|| "Subscription".into()));
        self.validate_directives(&schema)?;
        self.validate_schema_types(&schema)?;
        self.validate_default_values(&schema)?;
        schema.directives = self
            .directive_defs
            .iter()
            .map(|def| crate::graphql::GraphqlDirectiveDef {
                name: def.name.clone(),
                args: def
                    .args
                    .iter()
                    .map(|arg| crate::graphql::GraphqlDirectiveArg {
                        name: arg.name.clone(),
                        type_text: arg.type_text.clone(),
                        has_default: arg.has_default,
                    })
                    .collect(),
                repeatable: def.repeatable,
                locations: def.locations.clone(),
            })
            .collect();
        schema.types.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(schema)
    }
}

/// Parse a GraphQL SDL document into the introspection schema model.
pub fn parse_graphql_sdl(source: &str) -> Result<GraphqlSchema, String> {
    let tokens = lex(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        directive_defs: Vec::new(),
        directive_uses: Vec::new(),
        next_directive_node: 0,
        current_definition_pos: (1, 1),
        type_positions: BTreeMap::new(),
        default_values: Vec::new(),
    };
    parser.parse_document()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphql::{graphql_field_hints, graphql_field_signature, graphql_all_field_hints};

    const SDL: &str = r#"
"""Root query documentation"""
schema {
  query: RootQuery
  mutation: RootMutation
}

directive @auth(role: String = "user") repeatable on FIELD_DEFINITION | OBJECT

scalar DateTime

enum Role {
  """Administrator"""
  ADMIN
  USER @deprecated(reason: "legacy")
}

interface Node {
  id: ID!
}

interface Named {
  name: String!
}

type User implements Node & Named @auth(role: "admin") {
  """User id"""
  id: ID!
  name: String!
  role: Role!
  posts(limit: Int = 10, filter: [String!]): [Post!]!
}

type Post implements Node {
  id: ID!
  title: String!
  author: User
}

union SearchResult = User | Post

input UserFilter {
  q: String = ""
  role: Role
}

extend type User {
  email: String
}

type RootQuery {
  viewer: User
  search(filter: UserFilter, term: String): [SearchResult!]!
}

type RootMutation {
  updateRole(id: ID!, role: Role!): User
}
"#;

    #[test]
    fn sdl_parses_types_fields_args_roots_descriptions_and_extensions() {
        let schema = parse_graphql_sdl(SDL).unwrap();
        assert_eq!(schema.query_type.as_deref(), Some("RootQuery"));
        assert_eq!(schema.mutation_type.as_deref(), Some("RootMutation"));
        assert_eq!(schema.subscription_type, None);
        let user = schema.types.iter().find(|t| t.name == "User").unwrap();
        assert_eq!(user.kind, "OBJECT");
        let id = user.fields.iter().find(|f| f.name == "id").unwrap();
        assert_eq!(id.description, "User id");
        assert_eq!(id.type_text, "ID!");
        let posts = user.fields.iter().find(|f| f.name == "posts").unwrap();
        assert_eq!(posts.type_text, "[Post!]!");
        assert_eq!(posts.args_text, "limit: Int, filter: [String!]");
        assert_eq!(
            graphql_field_signature(posts),
            "posts(limit: Int, filter: [String!]): [Post!]!"
        );
        assert!(user.fields.iter().any(|f| f.name == "email" && f.type_text == "String"));

        let role = schema.types.iter().find(|t| t.name == "Role").unwrap();
        assert_eq!(role.kind, "ENUM");
        let admin = role.fields.iter().find(|f| f.name == "ADMIN").unwrap();
        assert_eq!(admin.description, "Administrator");
        assert_eq!(admin.type_text, "enum");

        let input = schema
            .types
            .iter()
            .find(|t| t.name == "UserFilter")
            .unwrap();
        assert_eq!(input.kind, "INPUT_OBJECT");
        assert_eq!(input.fields.len(), 2);
        let node = schema.types.iter().find(|t| t.name == "Node").unwrap();
        assert_eq!(node.kind, "INTERFACE");
        assert_eq!(node.fields.len(), 1);
        let union = schema
            .types
            .iter()
            .find(|t| t.name == "SearchResult")
            .unwrap();
        assert_eq!(union.kind, "UNION");
        assert!(schema
            .types
            .iter()
            .any(|t| t.name == "DateTime" && t.kind == "SCALAR"));

        let hints = graphql_field_hints(&schema, "query { ", 8);
        let names: Vec<&str> = hints.iter().map(|h| h.field_name.as_str()).collect();
        assert_eq!(names, vec!["search", "viewer"]);
        assert!(hints.iter().find(|h| h.field_name == "search").unwrap().has_args);
        let all = graphql_all_field_hints(&schema, "post");
        assert!(all.iter().any(|h| h.type_name == "Post"));
        let search_all = graphql_all_field_hints(&schema, "search");
        assert!(search_all
            .iter()
            .any(|h| h.type_name == "RootQuery" && h.field_name == "search"));
    }

    #[test]
    fn sdl_reports_readable_errors_for_malformed_documents() {
        let err = parse_graphql_sdl("type User { id: ID!").unwrap_err();
        assert!(err.contains("第 1 行"), "{err}");
        assert!(err.contains("未闭合"), "{err}");

        let err = parse_graphql_sdl("type User { id: ID! } type User { name: String }").unwrap_err();
        assert!(err.contains("重复定义类型 `User`"), "{err}");

        let err = parse_graphql_sdl("extend type Missing { id: ID }").unwrap_err();
        assert!(err.contains("尚未定义"), "{err}");

        let err = parse_graphql_sdl("type Broken { name: \"unterminated }").unwrap_err();
        assert!(err.contains("词法错误") && err.contains("未闭合"), "{err}");

        let err = parse_graphql_sdl("# only a comment\n").unwrap_err();
        assert!(err.contains("没有类型定义"), "{err}");

        let schema = parse_graphql_sdl("type Query { ok: Boolean }").unwrap();
        assert_eq!(schema.query_type.as_deref(), Some("Query"));

        let cases: &[(&str, &str, &str)] = &[
            (
                "unknown field type",
                "type Query { ok: Missing }",
                "类型 `Query` 字段 `ok` 引用了未知类型 `Missing`",
            ),
            (
                "unknown nested field type",
                "type Query { ok: [Missing!]! }",
                "类型 `Query` 字段 `ok` 引用了未知类型 `Missing`",
            ),
            (
                "input object as output type",
                "input In { value: String }\ntype Query { ok: In }",
                "类型 `Query` 字段 `ok` 的类型 `In` 不能作为输出类型",
            ),
            (
                "unknown argument type",
                "type Query { ok(x: Missing): Boolean }",
                "类型 `Query` 字段 `ok` 参数 `x` 引用了未知类型 `Missing`",
            ),
            (
                "output object as argument type",
                "type Query { ok(x: Query): Boolean }",
                "类型 `Query` 字段 `ok` 参数 `x` 的类型 `Query` 不能作为参数类型（必须是输入类型）",
            ),
            (
                "duplicate field",
                "type Query { ok: Boolean ok: String }",
                "类型 `Query` 字段 `ok` 重复定义",
            ),
            (
                "duplicate argument",
                "type Query { ok(x: String, x: Int): Boolean }",
                "类型 `Query` 字段 `ok` 参数 `x` 重复定义",
            ),
            (
                "input field output type",
                "input In { value: Query }\ntype Query { ok: Boolean }",
                "输入类型 `In` 字段 `value` 的类型 `Query` 不能作为输入字段类型（必须是输入类型）",
            ),
            (
                "duplicate input field",
                "input In { value: String value: Int }\ntype Query { ok: Boolean }",
                "输入类型 `In` 字段 `value` 重复定义",
            ),
            (
                "duplicate enum value",
                "enum Role { ADMIN ADMIN }\ntype Query { ok: Boolean }",
                "枚举 `Role` 值 `ADMIN` 重复定义",
            ),
            (
                "duplicate union member",
                "type Query { ok: Boolean }\nunion Result = Query | Query",
                "联合类型 `Result` 成员 `Query` 重复定义",
            ),
            (
                "non-object union member",
                "scalar S\ntype Query { ok: Boolean }\nunion Result = S",
                "联合类型 `Result` 成员 `S` 必须是对象类型（实际 SCALAR）",
            ),
            (
                "unknown union member",
                "type Query { ok: Boolean }\nunion Result = Missing",
                "联合类型 `Result` 引用了未知类型 `Missing`",
            ),
            (
                "unknown implemented interface",
                "type Query implements Missing { ok: Boolean }",
                "类型 `Query` 实现了未知接口 `Missing`",
            ),
            (
                "non-interface implement target",
                "type Foo { id: ID }\ntype Query implements Foo { ok: Boolean }",
                "类型 `Query` 实现的 `Foo` 不是接口类型（实际 OBJECT）",
            ),
            (
                "missing root type",
                "type User { id: ID }\nschema { query: Missing }",
                "Schema 查询根类型 `Missing` 未定义",
            ),
            (
                "non-object root type",
                "scalar S\nschema { query: S }",
                "Schema 查询根类型 `S` 必须是对象类型（实际 SCALAR）",
            ),
            (
                "oneOf non-null field",
                "input Pick @oneOf { id: ID! }\ntype Query { ok: Boolean }",
                "@oneOf 输入对象 `Pick` 字段 `id` 必须为可空类型",
            ),
            (
                "oneOf field with default",
                "input Pick @oneOf { id: ID = null }\ntype Query { ok: Boolean }",
                "@oneOf 输入对象 `Pick` 字段 `id` 不能有默认值",
            ),
            (
                "non-null input cycle",
                "input A { a: B! }\ninput B { b: A! }\ntype Query { f(a: A): Boolean }",
                "输入对象 `A` 存在非空循环引用：A -> B -> A",
            ),
            (
                "field argument default wrong type",
                "type Query { ok(limit: Int = \"x\"): Boolean }",
                "字段 `ok` 参数 `limit` 的默认值类型不匹配（类型 Int）：期望 Int 整数字面量",
            ),
            (
                "input field default wrong type",
                "input Filter { active: Boolean = \"yes\" }\ntype Query { ok(filter: Filter): Boolean }",
                "输入字段 `Filter.active` 的默认值类型不匹配（类型 Boolean）：期望布尔值 true / false",
            ),
            (
                "directive argument default wrong type",
                "directive @tag(level: Int = \"x\") on FIELD_DEFINITION\ntype Query { ok: Boolean }",
                "指令 `@tag` 参数 `level` 的默认值类型不匹配（类型 Int）：期望 Int 整数字面量",
            ),
            (
                "input object default missing required field",
                "input Filter { active: Boolean! }\ntype Query { ok(filter: Filter = {}): Boolean }",
                "输入对象 `Filter` 缺少必填字段 `active`（类型 Boolean!）",
            ),
            (
                "default value variable reference",
                "type Query { ok(limit: Int = $x): Boolean }",
                "SDL 值中不允许使用变量",
            ),
            (
                "directive literal missing input required field",
                "directive @f(filter: Filter) on FIELD_DEFINITION\ninput Filter { term: String! }\ntype Query { ok: Boolean @f(filter: {}) }",
                "输入对象 `Filter` 缺少必填字段 `term`（类型 String!）",
            ),
            (
                "directive literal oneOf multiple fields",
                "directive @f(filter: Filter) on FIELD_DEFINITION\ninput Filter @oneOf { a: String b: String }\ntype Query { ok: Boolean @f(filter: { a: \"x\", b: \"y\" }) }",
                "oneOf 输入对象 `Filter` 必须且只能提供一个字段（实际 2 个）",
            ),
            (
                "interface implementation missing field",
                "interface Node { id: ID! }\ntype User implements Node { name: String }\ntype Query { ok: Boolean }",
                "类型 `User` 实现接口 `Node` 缺少字段 `id`",
            ),
            (
                "interface implementation incompatible return type",
                "interface Node { id: ID! }\ntype User implements Node { id: String! }\ntype Query { ok: Boolean }",
                "类型 `User` 字段 `id` 与接口 `Node` 同名字段类型不兼容（接口 ID!，实际 String!）",
            ),
            (
                "interface implementation missing argument",
                "interface Node { items(first: Int): [String] }\ntype User implements Node { items: [String] }\ntype Query { ok: Boolean }",
                "类型 `User` 字段 `items` 实现接口 `Node` 时缺少参数 `first`",
            ),
            (
                "interface implementation incompatible argument type",
                "interface Node { items(first: Int): [String] }\ntype User implements Node { items(first: String): [String] }\ntype Query { ok: Boolean }",
                "类型 `User` 字段 `items` 参数 `first` 与接口 `Node` 类型不兼容（接口 Int，实际 String）",
            ),
            (
                "interface implementation extra required argument",
                "interface Node { items(first: Int): [String] }\ntype User implements Node { items(first: Int, after: String!): [String] }\ntype Query { ok: Boolean }",
                "类型 `User` 字段 `items` 新增参数 `after` 必须为可空或带默认值（实现接口 `Node`）",
            ),
            (
                "interface extending interface missing field",
                "interface Node { id: ID! }\ninterface Named implements Node { name: String! }\ntype Query { ok: Boolean }",
                "类型 `Named` 实现接口 `Node` 缺少字段 `id`",
            ),
            (
                "extend type kind mismatch",
                "type Foo { id: ID }\nextend input Foo { name: String }",
                "类型 `Foo` 已定义为 OBJECT，不能扩展为 INPUT_OBJECT",
            ),
            (
                "extend enum as object kind mismatch",
                "enum E { A }\nextend type E { id: ID }",
                "类型 `E` 已定义为 ENUM，不能扩展为 OBJECT",
            ),
            (
                "duplicate schema root operation",
                "type A { x: String }\ntype B { x: String }\nschema { query: A query: B }",
                "schema 重复声明 query 根类型",
            ),
            (
                "duplicate directive location",
                "directive @tag on FIELD | FIELD\ntype Query { ok: Boolean }",
                "指令 `@tag` 重复声明位置 `FIELD`",
            ),
        ];
        for (label, sdl, expected) in cases {
            let err = match parse_graphql_sdl(sdl) {
                Ok(_) => panic!("expected `{label}` to fail"),
                Err(err) => err,
            };
            assert!(
                err.contains(expected),
                "{label}: expected `{expected}` in `{err}`"
            );
        }

        let nullable = parse_graphql_sdl(
            "type Query { f(a: A, b: B): Boolean }\ninput A { a: A }\ninput B { b: [B!]! }",
        )
        .expect("nullable / list input cycles are allowed");
        assert!(nullable.types.iter().any(|ty| ty.name == "A"));
        let one_of = parse_graphql_sdl(
            "type Query { search(by: Pick): String }\ninput Pick @oneOf { id: ID email: String }",
        )
        .expect("valid @oneOf input object");
        assert!(one_of
            .types
            .iter()
            .find(|ty| ty.name == "Pick")
            .unwrap()
            .is_one_of);
        parse_graphql_sdl(
            "enum Role { ADMIN }\ninput Filter { active: Boolean! limit: Int = 10 role: Role = ADMIN }\ndirective @tag(level: Int = 2) on FIELD_DEFINITION\ntype Query { ok(limit: Int = 1, filter: Filter = { active: true }): Boolean @tag }",
        )
        .expect("valid default values");
        parse_graphql_sdl(
            "interface Node { id: ID name: String! items(first: Int): [String] }\ntype User implements Node { id: ID! name: String! items(first: Int, after: String, limit: Int = 10): [String!]! }\ntype Query { node: Node }",
        )
        .expect("covariant interface fields and optional extra arguments are allowed");
    }

    #[test]
    fn sdl_validates_directive_definitions_arguments_locations_and_repetition() {
        // Valid custom directives, repeatable usage, defaults, enum / input
        // object literals and built-in directives.
        let valid = r#"
directive @auth(role: Role = USER, filter: Filter, tags: [String!]) repeatable on FIELD_DEFINITION | OBJECT
directive @optional(id: ID! = "default") on FIELD_DEFINITION | ARGUMENT_DEFINITION
enum Role { ADMIN USER }
input Filter { term: String! limit: Int }
scalar DateTime @specifiedBy(url: "https://example.com/date")
type Query {
  users(
    id: ID! @optional
  ): [String!]! @auth(role: ADMIN, filter: { term: "x", limit: 2 }, tags: ["a", "b"]) @auth @deprecated(reason: "old")
  createdAt: DateTime
}
"#;
        let schema = parse_graphql_sdl(valid).expect("valid SDL directives");
        assert_eq!(schema.query_type.as_deref(), Some("Query"));

        let cases: Vec<(&str, &str, &str)> = vec![
            (
                "unknown directive",
                "type Query { ok: Boolean @missing }",
                "未知指令 `@missing`",
            ),
            (
                "wrong location",
                "directive @onlyField(flag: Boolean) on FIELD_DEFINITION\ntype Query @onlyField(flag: true) { ok: Boolean }",
                "不能用于 `OBJECT`",
            ),
            (
                "missing required arg",
                "directive @req(id: ID!) on FIELD_DEFINITION\ntype Query { ok: Boolean @req }",
                "缺少必填参数 `id`",
            ),
            (
                "unknown arg",
                "directive @only(flag: Boolean) on FIELD_DEFINITION\ntype Query { ok: Boolean @only(nope: true) }",
                "不支持参数 `nope`",
            ),
            (
                "duplicate arg",
                "directive @only(flag: Boolean) on FIELD_DEFINITION\ntype Query { ok: Boolean @only(flag: true, flag: false) }",
                "参数 `flag` 重复",
            ),
            (
                "wrong scalar type",
                "directive @only(flag: Boolean) on FIELD_DEFINITION\ntype Query { ok: Boolean @only(flag: \"yes\") }",
                "期望 Boolean",
            ),
            (
                "non-null null",
                "directive @only(id: ID!) on FIELD_DEFINITION\ntype Query { ok: Boolean @only(id: null) }",
                "非空，不能为 null",
            ),
            (
                "unknown enum value",
                "directive @choice(role: Role) on FIELD_DEFINITION\nenum Role { ADMIN }\ntype Query { ok: Boolean @choice(role: BAD) }",
                "枚举 `Role` 不存在值 `BAD`",
            ),
            (
                "wrong input field type",
                "directive @f(filter: Filter) on FIELD_DEFINITION\ninput Filter { term: String! }\ntype Query { ok: Boolean @f(filter: { term: 1 }) }",
                "期望字符串字面量",
            ),
            (
                "unknown input field",
                "directive @f(filter: Filter) on FIELD_DEFINITION\ninput Filter { term: String }\ntype Query { ok: Boolean @f(filter: { nope: \"x\" }) }",
                "不存在字段 `nope`",
            ),
            (
                "list expected",
                "directive @tags(tags: [String!]!) on FIELD_DEFINITION\ntype Query { ok: Boolean @tags(tags: \"a\") }",
                "列表值",
            ),
            (
                "non-repeatable duplicate",
                "directive @once on FIELD_DEFINITION\ntype Query { ok: Boolean @once @once }",
                "未声明 repeatable",
            ),
            (
                "builtin deprecated arg type",
                "type Query { ok: Boolean @deprecated(reason: 123) }",
                "期望字符串字面量",
            ),
            (
                "builtin deprecated wrong location",
                "type Query @deprecated(reason: \"x\") { ok: Boolean }",
                "不能用于 `OBJECT`",
            ),
            (
                "builtin specifiedBy missing url",
                "scalar DateTime @specifiedBy",
                "缺少必填参数 `url`",
            ),
            (
                "unknown directive arg type",
                "directive @bad(a: Missing) on FIELD_DEFINITION\ntype Query { ok: Boolean }",
                "未知类型 `Missing`",
            ),
            (
                "duplicate directive definition",
                "directive @dup on FIELD_DEFINITION\ndirective @dup on FIELD_DEFINITION\ntype Query { ok: Boolean }",
                "重复定义指令 `@dup`",
            ),
            (
                "duplicate builtin definition",
                "directive @deprecated(reason: String) on FIELD_DEFINITION\ntype Query { ok: Boolean }",
                "重复定义指令 `@deprecated`",
            ),
            (
                "unknown directive location",
                "directive @badLoc on NOPE\ntype Query { ok: Boolean }",
                "未知位置 `NOPE`",
            ),
            (
                "directive definition arg type must be input type",
                "directive @badObj(obj: Query) on FIELD_DEFINITION\ntype Query { ok: Boolean }",
                "不能作为指令参数类型",
            ),
        ];
        for (label, sdl, expected) in cases {
            let err = match parse_graphql_sdl(sdl) {
                Ok(_) => panic!("expected `{label}` to fail"),
                Err(err) => err,
            };
            assert!(
                err.contains(expected),
                "{label}: expected `{expected}` in `{err}`"
            );
            assert!(
                err.contains("GraphQL SDL 解析错误：第 "),
                "{label}: missing line/column prefix: {err}"
            );
        }
    }
}
