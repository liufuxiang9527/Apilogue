//! Proto2 / proto3 parser and schema registry (PRO-06 / PRO-10).
//!
//! Supports the common `.proto` surface used by API testing: package,
//! imports (with import paths + well-known built-ins), messages, nested
//! messages, enums, oneofs, maps, repeated / optional / required fields,
//! services and unary / streaming RPC declarations. `FileDescriptorProto`
//! payloads returned by server reflection are converted into the same AST.

use crate::GrpcError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, GrpcError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldLabel {
    Optional,
    Required,
    Repeated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Double,
    Float,
    Int32,
    Int64,
    Uint32,
    Uint64,
    Sint32,
    Sint64,
    Fixed32,
    Fixed64,
    Sfixed32,
    Sfixed64,
    Bool,
    String,
    Bytes,
    Message(String),
    Enum(String),
    Map(Box<FieldKind>, Box<FieldKind>),
}

impl FieldKind {
    pub fn is_message(&self) -> bool {
        matches!(self, FieldKind::Message(_))
    }
    pub fn type_name(&self) -> Option<&str> {
        match self {
            FieldKind::Message(name) | FieldKind::Enum(name) => Some(name),
            _ => None,
        }
    }
    pub fn map_value(&self) -> Option<&FieldKind> {
        match self {
            FieldKind::Map(_, value) => Some(value),
            _ => None,
        }
    }
    pub fn packable(&self) -> bool {
        !matches!(
            self,
            FieldKind::String
                | FieldKind::Bytes
                | FieldKind::Message(_)
                | FieldKind::Map(_, _)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDescriptor {
    pub name: String,
    pub json_name: String,
    pub number: u32,
    pub label: FieldLabel,
    pub kind: FieldKind,
    pub oneof: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageDescriptor {
    pub name: String,
    pub full_name: String,
    pub fields: Vec<FieldDescriptor>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumDescriptor {
    pub name: String,
    pub full_name: String,
    pub values: Vec<(String, i32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodDescriptor {
    pub name: String,
    pub full_path: String,
    pub input_type: String,
    pub output_type: String,
    pub client_streaming: bool,
    pub server_streaming: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GrpcCallKind {
    Unary,
    ServerStreaming,
    ClientStreaming,
    BidiStreaming,
}

impl GrpcCallKind {
    pub fn label(self) -> &'static str {
        match self {
            GrpcCallKind::Unary => "Unary",
            GrpcCallKind::ServerStreaming => "Server Streaming",
            GrpcCallKind::ClientStreaming => "Client Streaming",
            GrpcCallKind::BidiStreaming => "Bidirectional Streaming",
        }
    }
    pub fn short_label(self) -> &'static str {
        match self {
            GrpcCallKind::Unary => "Unary",
            GrpcCallKind::ServerStreaming => "Server Stream",
            GrpcCallKind::ClientStreaming => "Client Stream",
            GrpcCallKind::BidiStreaming => "Bidi Stream",
        }
    }
    pub fn request_streaming(self) -> bool {
        matches!(self, GrpcCallKind::ClientStreaming | GrpcCallKind::BidiStreaming)
    }
    pub fn response_streaming(self) -> bool {
        matches!(self, GrpcCallKind::ServerStreaming | GrpcCallKind::BidiStreaming)
    }
}

impl MethodDescriptor {
    pub fn call_kind(&self) -> GrpcCallKind {
        match (self.client_streaming, self.server_streaming) {
            (false, false) => GrpcCallKind::Unary,
            (false, true) => GrpcCallKind::ServerStreaming,
            (true, false) => GrpcCallKind::ClientStreaming,
            (true, true) => GrpcCallKind::BidiStreaming,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceDescriptor {
    pub name: String,
    pub full_name: String,
    pub methods: Vec<MethodDescriptor>,
}

/// Cloneable registry of all loaded messages, enums and services.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GrpcSchema {
    pub messages: BTreeMap<String, MessageDescriptor>,
    pub enums: BTreeMap<String, EnumDescriptor>,
    pub services: BTreeMap<String, ServiceDescriptor>,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrpcMethodInfo {
    pub service: String,
    pub name: String,
    pub full_path: String,
    pub input_type: String,
    pub output_type: String,
    pub client_streaming: bool,
    pub server_streaming: bool,
    pub kind: GrpcCallKind,
}

impl GrpcSchema {
    pub fn methods(&self) -> Vec<GrpcMethodInfo> {
        let mut out = Vec::new();
        for service in self.services.values() {
            for method in &service.methods {
                out.push(GrpcMethodInfo {
                    service: service.full_name.clone(),
                    name: method.name.clone(),
                    full_path: method.full_path.clone(),
                    input_type: method.input_type.clone(),
                    output_type: method.output_type.clone(),
                    client_streaming: method.client_streaming,
                    server_streaming: method.server_streaming,
                    kind: method.call_kind(),
                });
            }
        }
        out
    }

    pub fn method_by_path(&self, full_path: &str) -> Option<&MethodDescriptor> {
        let service_name = full_path
            .trim_start_matches('/')
            .split('/')
            .next()?;
        let method_name = full_path
            .trim_start_matches('/')
            .split('/')
            .nth(1)?;
        self.services
            .get(service_name)
            .and_then(|service| service.methods.iter().find(|m| m.name == method_name))
    }

    pub fn method_by_name(&self, service: &str, name: &str) -> Option<&MethodDescriptor> {
        self.services
            .get(service)
            .and_then(|s| s.methods.iter().find(|m| m.name == name))
    }

    pub fn message(&self, name: &str) -> Option<&MessageDescriptor> {
        self.messages.get(name.trim_start_matches('.'))
    }

    pub fn enum_type(&self, name: &str) -> Option<&EnumDescriptor> {
        self.enums.get(name.trim_start_matches('.'))
    }

    /// Merge another schema (e.g. reflection results for multiple services).
    pub fn merge(&mut self, other: GrpcSchema) {
        self.messages.extend(other.messages);
        self.enums.extend(other.enums);
        self.services.extend(other.services);
        for file in other.files {
            if !self.files.contains(&file) {
                self.files.push(file);
            }
        }
    }
}

/* ------------------------------- tokenizer ------------------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Num(String),
    Str(String),
    Sym(char),
}

fn tokenize(input: &str) -> Result<Vec<Tok>> {
    let chars: Vec<char> = input.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == quote {
                    i += 1;
                    closed = true;
                    break;
                }
                if ch == '\\' && i + 1 < chars.len() {
                    let next = chars[i + 1];
                    i += 2;
                    match next {
                        'n' => s.push('\n'),
                        'r' => s.push('\r'),
                        't' => s.push('\t'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        '\'' => s.push('\''),
                        other => s.push(other),
                    }
                    continue;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err(GrpcError::new("proto 字符串未闭合"));
            }
            out.push(Tok::Str(s));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit())) {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || matches!(chars[i], '.' | 'x' | 'X' | '+' | '-'))
            {
                i += 1;
            }
            out.push(Tok::Num(chars[start..i].iter().collect()));
            continue;
        }
        if "{}()[]<>=;,.-+:".contains(c) {
            out.push(Tok::Sym(c));
            i += 1;
            continue;
        }
        return Err(GrpcError::new(format!(
            "proto 词法错误：意外字符 `{c}`"
        )));
    }
    Ok(out)
}

/* --------------------------------- AST ---------------------------------- */

#[derive(Clone, Debug, Default)]
pub struct ParsedFile {
    pub name: String,
    pub package: String,
    pub imports: Vec<String>,
    messages: Vec<MessageAst>,
    enums: Vec<EnumAst>,
    services: Vec<ServiceAst>,
}

#[derive(Clone, Debug, Default)]
struct MessageAst {
    name: String,
    fields: Vec<FieldAst>,
    messages: Vec<MessageAst>,
    enums: Vec<EnumAst>,
}

#[derive(Clone, Debug)]
struct FieldAst {
    name: String,
    type_name: TypeAst,
    number: u32,
    label: FieldLabel,
    json_name: Option<String>,
    oneof: Option<String>,
}

#[derive(Clone, Debug)]
enum TypeAst {
    Scalar(String),
    Named(String),
    Map(Box<TypeAst>, Box<TypeAst>),
}

#[derive(Clone, Debug, Default)]
struct EnumAst {
    name: String,
    values: Vec<(String, i32)>,
}

#[derive(Clone, Debug)]
struct ServiceAst {
    name: String,
    methods: Vec<MethodAst>,
}

#[derive(Clone, Debug)]
struct MethodAst {
    name: String,
    input: String,
    output: String,
    client_streaming: bool,
    server_streaming: bool,
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn new(text: &str) -> Result<Self> {
        Ok(Self {
            toks: tokenize(text)?,
            pos: 0,
        })
    }
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }
    fn next(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }
    fn eat_sym(&mut self, ch: char) -> bool {
        if self.peek() == Some(&Tok::Sym(ch)) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect_sym(&mut self, ch: char) -> Result<()> {
        if self.eat_sym(ch) {
            Ok(())
        } else {
            Err(GrpcError::new(format!(
                "proto 语法错误：期望 `{ch}`，实际 `{:?}`",
                self.peek()
            )))
        }
    }
    fn expect_ident(&mut self) -> Result<String> {
        match self.next() {
            Some(Tok::Ident(s)) => Ok(s),
            other => Err(GrpcError::new(format!(
                "proto 语法错误：期望标识符，实际 `{other:?}`"
            ))),
        }
    }
    fn eat_ident(&mut self, want: &str) -> bool {
        if matches!(self.peek(), Some(Tok::Ident(s)) if s == want) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn parse_qualified(&mut self) -> Result<String> {
        let mut out = String::new();
        if self.eat_sym('.') {
            out.push('.');
        }
        out.push_str(&self.expect_ident()?);
        while self.eat_sym('.') {
            out.push('.');
            out.push_str(&self.expect_ident()?);
        }
        Ok(out)
    }
    fn parse_string(&mut self) -> Result<String> {
        match self.next() {
            Some(Tok::Str(s)) => Ok(s),
            other => Err(GrpcError::new(format!(
                "proto 语法错误：期望字符串，实际 `{other:?}`"
            ))),
        }
    }
    fn parse_signed_int(&mut self) -> Result<i64> {
        let negative = self.eat_sym('-');
        if !negative {
            let _ = self.eat_sym('+');
        }
        match self.next() {
            Some(Tok::Num(raw)) => {
                let value = if let Some(hex) = raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
                    i64::from_str_radix(hex, 16)
                } else {
                    raw.parse::<i64>()
                }
                .map_err(|_| GrpcError::new(format!("proto 数字无效：{raw}")))?;
                Ok(if negative { -value } else { value })
            }
            other => Err(GrpcError::new(format!(
                "proto 语法错误：期望数字，实际 `{other:?}`"
            ))),
        }
    }
    fn skip_statement(&mut self) -> Result<()> {
        let mut depth = 0usize;
        while let Some(tok) = self.next() {
            match tok {
                Tok::Sym('{') => depth += 1,
                Tok::Sym('}') => {
                    if depth == 0 {
                        return Ok(());
                    }
                    depth -= 1;
                    if depth == 0 {
                        let _ = self.eat_sym(';');
                        return Ok(());
                    }
                }
                Tok::Sym(';') if depth == 0 => return Ok(()),
                _ => {}
            }
        }
        Ok(())
    }
    fn parse_file(&mut self, name: &str) -> Result<ParsedFile> {
        let mut file = ParsedFile {
            name: name.to_string(),
            ..Default::default()
        };
        while self.peek().is_some() {
            if self.eat_sym(';') {
                continue;
            }
            let Some(Tok::Ident(kw)) = self.peek().cloned() else {
                return Err(GrpcError::new(format!(
                    "proto 顶层语法错误：`{:?}`",
                    self.peek()
                )));
            };
            match kw.as_str() {
                "syntax" | "edition" | "option" => {
                    self.next();
                    self.skip_statement()?;
                }
                "package" => {
                    self.next();
                    file.package = self.parse_qualified()?;
                    self.expect_sym(';')?;
                }
                "import" => {
                    self.next();
                    let _ = self.eat_ident("public") || self.eat_ident("weak");
                    let path = self.parse_string()?;
                    self.expect_sym(';')?;
                    file.imports.push(path);
                }
                "message" => {
                    self.next();
                    file.messages.push(self.parse_message()?);
                }
                "enum" => {
                    self.next();
                    file.enums.push(self.parse_enum()?);
                }
                "service" => {
                    self.next();
                    file.services.push(self.parse_service()?);
                }
                "extend" => {
                    self.next();
                    let _ = self.parse_qualified();
                    self.skip_statement()?;
                }
                other => {
                    return Err(GrpcError::new(format!(
                        "proto 顶层不支持的关键字 `{other}`"
                    )));
                }
            }
        }
        Ok(file)
    }
    fn parse_message(&mut self) -> Result<MessageAst> {
        let name = self.expect_ident()?;
        self.expect_sym('{')?;
        let mut msg = MessageAst {
            name,
            ..Default::default()
        };
        while !self.eat_sym('}') {
            if self.peek().is_none() {
                return Err(GrpcError::new("proto message 块未闭合"));
            }
            if self.eat_sym(';') {
                continue;
            }
            let Some(Tok::Ident(kw)) = self.peek().cloned() else {
                return Err(GrpcError::new(format!(
                    "proto message `{}` 内语法错误：`{:?}`",
                    msg.name,
                    self.peek()
                )));
            };
            match kw.as_str() {
                "message" => {
                    self.next();
                    msg.messages.push(self.parse_message()?);
                }
                "enum" => {
                    self.next();
                    msg.enums.push(self.parse_enum()?);
                }
                "option" | "reserved" | "extensions" | "extend" => {
                    self.next();
                    self.skip_statement()?;
                }
                "oneof" => {
                    self.next();
                    let oneof_name = self.expect_ident()?;
                    self.expect_sym('{')?;
                    while !self.eat_sym('}') {
                        if self.peek().is_none() {
                            return Err(GrpcError::new("proto oneof 块未闭合"));
                        }
                        if self.eat_sym(';') {
                            continue;
                        }
                        if self.eat_ident("option") {
                            self.skip_statement()?;
                            continue;
                        }
                        let field = self.parse_field(Some(oneof_name.clone()))?;
                        msg.fields.push(field);
                    }
                }
                _ => {
                    let field = self.parse_field(None)?;
                    msg.fields.push(field);
                }
            }
        }
        Ok(msg)
    }
    fn parse_field(&mut self, oneof: Option<String>) -> Result<FieldAst> {
        let mut label = FieldLabel::Optional;
        let mut explicit_label = false;
        if oneof.is_none() {
            if self.eat_ident("repeated") {
                label = FieldLabel::Repeated;
                explicit_label = true;
            } else if self.eat_ident("required") {
                label = FieldLabel::Required;
                explicit_label = true;
            } else if self.eat_ident("optional") {
                label = FieldLabel::Optional;
                explicit_label = true;
            }
        }
        let _ = explicit_label;
        let type_name = self.parse_type()?;
        let name = self.expect_ident()?;
        self.expect_sym('=')?;
        let number = self.parse_signed_int()?;
        if number <= 0 || number > 536_870_911 {
            return Err(GrpcError::new(format!(
                "字段 `{name}` 的编号 {number} 超出范围"
            )));
        }
        let mut json_name = None;
        if self.eat_sym('[') {
            let mut depth = 1usize;
            let start = self.pos;
            while let Some(tok) = self.peek() {
                if *tok == Tok::Sym('[') {
                    depth += 1;
                } else if *tok == Tok::Sym(']') {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                self.pos += 1;
            }
            let end = self.pos;
            self.expect_sym(']')?;
            // Extract `json_name = "..."` from the option slice.
            let mut i = start;
            while i + 2 < end {
                if let (Tok::Ident(k), Tok::Sym('='), Tok::Str(s)) =
                    (&self.toks[i], &self.toks[i + 1], &self.toks[i + 2])
                {
                    if k == "json_name" {
                        json_name = Some(s.clone());
                    }
                }
                i += 1;
            }
        }
        self.expect_sym(';')?;
        Ok(FieldAst {
            name,
            type_name,
            number: number as u32,
            label,
            json_name,
            oneof,
        })
    }
    fn parse_type(&mut self) -> Result<TypeAst> {
        if self.eat_ident("map") {
            self.expect_sym('<')?;
            let key = self.parse_type()?;
            self.expect_sym(',')?;
            let value = self.parse_type()?;
            self.expect_sym('>')?;
            return Ok(TypeAst::Map(Box::new(key), Box::new(value)));
        }
        let name = self.parse_qualified()?;
        if name.starts_with('.') {
            Ok(TypeAst::Named(name))
        } else if is_scalar_name(&name) {
            Ok(TypeAst::Scalar(name))
        } else {
            Ok(TypeAst::Named(name))
        }
    }
    fn parse_enum(&mut self) -> Result<EnumAst> {
        let name = self.expect_ident()?;
        self.expect_sym('{')?;
        let mut values = Vec::new();
        while !self.eat_sym('}') {
            if self.peek().is_none() {
                return Err(GrpcError::new("proto enum 块未闭合"));
            }
            if self.eat_sym(';') {
                continue;
            }
            if self.eat_ident("option") || self.eat_ident("reserved") {
                self.skip_statement()?;
                continue;
            }
            let value_name = self.expect_ident()?;
            self.expect_sym('=')?;
            let value = self.parse_signed_int()?;
            if self.eat_sym('[') {
                let mut depth = 1usize;
                while let Some(tok) = self.next() {
                    if tok == Tok::Sym('[') {
                        depth += 1;
                    } else if tok == Tok::Sym(']') {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
            self.expect_sym(';')?;
            values.push((value_name, value as i32));
        }
        Ok(EnumAst { name, values })
    }
    fn parse_service(&mut self) -> Result<ServiceAst> {
        let name = self.expect_ident()?;
        self.expect_sym('{')?;
        let mut methods = Vec::new();
        while !self.eat_sym('}') {
            if self.peek().is_none() {
                return Err(GrpcError::new("proto service 块未闭合"));
            }
            if self.eat_sym(';') {
                continue;
            }
            if self.eat_ident("option") {
                self.skip_statement()?;
                continue;
            }
            if !self.eat_ident("rpc") {
                return Err(GrpcError::new(format!(
                    "proto service `{name}` 内期望 `rpc`，实际 `{:?}`",
                    self.peek()
                )));
            }
            let method_name = self.expect_ident()?;
            self.expect_sym('(')?;
            let client_streaming = self.eat_ident("stream");
            let input = self.parse_qualified()?;
            self.expect_sym(')')?;
            if !self.eat_ident("returns") {
                return Err(GrpcError::new("proto rpc 缺少 `returns`"));
            }
            self.expect_sym('(')?;
            let server_streaming = self.eat_ident("stream");
            let output = self.parse_qualified()?;
            self.expect_sym(')')?;
            if self.eat_sym('{') {
                let mut depth = 1usize;
                while let Some(tok) = self.next() {
                    if tok == Tok::Sym('{') {
                        depth += 1;
                    } else if tok == Tok::Sym('}') {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
                let _ = self.eat_sym(';');
            } else {
                self.expect_sym(';')?;
            }
            methods.push(MethodAst {
                name: method_name,
                input,
                output,
                client_streaming,
                server_streaming,
            });
        }
        Ok(ServiceAst { name, methods })
    }
}

fn is_scalar_name(name: &str) -> bool {
    matches!(
        name,
        "double"
            | "float"
            | "int32"
            | "int64"
            | "uint32"
            | "uint64"
            | "sint32"
            | "sint64"
            | "fixed32"
            | "fixed64"
            | "sfixed32"
            | "sfixed64"
            | "bool"
            | "string"
            | "bytes"
    )
}

fn scalar_kind(name: &str) -> Option<FieldKind> {
    Some(match name {
        "double" => FieldKind::Double,
        "float" => FieldKind::Float,
        "int32" => FieldKind::Int32,
        "int64" => FieldKind::Int64,
        "uint32" => FieldKind::Uint32,
        "uint64" => FieldKind::Uint64,
        "sint32" => FieldKind::Sint32,
        "sint64" => FieldKind::Sint64,
        "fixed32" => FieldKind::Fixed32,
        "fixed64" => FieldKind::Fixed64,
        "sfixed32" => FieldKind::Sfixed32,
        "sfixed64" => FieldKind::Sfixed64,
        "bool" => FieldKind::Bool,
        "string" => FieldKind::String,
        "bytes" => FieldKind::Bytes,
        _ => return None,
    })
}

/* --------------------------- file loading / build -------------------------- */

/// Parse one `.proto` file and all its imports from the file directory plus
/// extra import paths. Well-known `google/protobuf/*` and `google/rpc/*`
/// imports are supplied by the built-in descriptors.
pub fn load_proto_schema(path: &Path, import_paths: &[PathBuf]) -> Result<GrpcSchema> {
    let mut files = Vec::new();
    let mut seen_canonical: HashSet<PathBuf> = HashSet::new();
    let mut context = FileLoadContext {
        import_paths: import_paths.to_vec(),
        files: &mut files,
        seen_canonical: &mut seen_canonical,
        depth: 0,
    };
    let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let display_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("proto")
        .to_string();
    context.load_file(&canonical, Some(&display_name))?;
    build_schema(&files)
}

struct FileLoadContext<'a> {
    import_paths: Vec<PathBuf>,
    files: &'a mut Vec<ParsedFile>,
    seen_canonical: &'a mut HashSet<PathBuf>,
    depth: usize,
}

impl FileLoadContext<'_> {
    fn resolve_import(&self, current_dir: &Path, import: &str) -> Option<PathBuf> {
        let direct = current_dir.join(import);
        if direct.is_file() {
            return Some(direct);
        }
        for root in &self.import_paths {
            let candidate = root.join(import);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    fn load_file(&mut self, path: &Path, name_override: Option<&str>) -> Result<()> {
        if self.depth > 32 {
            return Err(GrpcError::new("proto import 嵌套过深"));
        }
        let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if !self.seen_canonical.insert(canonical.clone()) {
            return Ok(());
        }
        let text = std::fs::read_to_string(&canonical).map_err(|e| {
            GrpcError::new(format!("无法读取 proto 文件 `{}`：{e}", path.display()))
        })?;
        let display_name = name_override
            .map(str::to_string)
            .or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "proto".into());
        let mut parser = Parser::new(&text)?;
        let file = parser.parse_file(&display_name)?;
        let imports = file.imports.clone();
        let current_dir = path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf();
        self.files.push(file);
        for import in imports {
            if import.starts_with("google/protobuf/") || import.starts_with("google/rpc/") {
                continue;
            }
            let Some(resolved) = self.resolve_import(&current_dir, &import) else {
                return Err(GrpcError::new(format!(
                    "proto 文件 `{display_name}` 无法解析 import `{import}`（请检查导入路径）"
                )));
            };
            self.depth += 1;
            let res = self.load_file(&resolved, Some(&import));
            self.depth -= 1;
            res?;
        }
        Ok(())
    }
}

fn default_json_name(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

fn resolve_type(
    schema: &GrpcSchema,
    scope: &str,
    type_name: &str,
) -> Result<(FieldKind, bool)> {
    if type_name.starts_with('.') {
        let name = type_name.trim_start_matches('.').to_string();
        if let Some(kind) = scalar_kind(&name) {
            return Ok((kind, false));
        }
        if schema.messages.contains_key(&name) {
            return Ok((FieldKind::Message(name), true));
        }
        if schema.enums.contains_key(&name) {
            return Ok((FieldKind::Enum(name), true));
        }
        return Err(GrpcError::new(format!("未知 proto 类型 `{type_name}`")));
    }
    if let Some(kind) = scalar_kind(type_name) {
        return Ok((kind, false));
    }
    // Walk from the containing scope up to the package root.
    let mut parts: Vec<&str> = scope.split('.').filter(|p| !p.is_empty()).collect();
    loop {
        let candidate = if parts.is_empty() {
            type_name.to_string()
        } else {
            format!("{}.{}", parts.join("."), type_name)
        };
        if schema.messages.contains_key(&candidate) {
            return Ok((FieldKind::Message(candidate), true));
        }
        if schema.enums.contains_key(&candidate) {
            return Ok((FieldKind::Enum(candidate), true));
        }
        if parts.is_empty() {
            break;
        }
        parts.pop();
    }
    Err(GrpcError::new(format!(
        "未知 proto 类型 `{type_name}`（作用域 `{scope}`）"
    )))
}

fn build_schema(files: &[ParsedFile]) -> Result<GrpcSchema> {
    let mut schema = builtin_schema();
    for file in files {
        if file.name.starts_with("google/protobuf/") || file.name.starts_with("google/rpc/") {
            continue;
        }
        if !schema.files.contains(&file.name) {
            schema.files.push(file.name.clone());
        }
        let package = file.package.trim_matches('.').to_string();
        register_file_symbols(&mut schema, file, &package)?;
    }
    // Resolve fields and methods now that all symbols are registered.
    for file in files {
        if file.name.starts_with("google/protobuf/") || file.name.starts_with("google/rpc/") {
            continue;
        }
        let package = file.package.trim_matches('.').to_string();
        for msg in &file.messages {
            resolve_message(&mut schema, msg, &package)?;
        }
        for service in &file.services {
            let full_name = if package.is_empty() {
                service.name.clone()
            } else {
                format!("{package}.{}", service.name)
            };
            let mut methods = Vec::new();
            for method in &service.methods {
                let (input_kind, _) = resolve_type(&schema, &package, &method.input)?;
                let output_kind = resolve_type(&schema, &package, &method.output)?.0;
                let FieldKind::Message(input_type) = input_kind else {
                    return Err(GrpcError::new(format!(
                        "rpc `{}` 请求类型必须是 message",
                        method.name
                    )));
                };
                let FieldKind::Message(output_type) = output_kind else {
                    return Err(GrpcError::new(format!(
                        "rpc `{}` 响应类型必须是 message",
                        method.name
                    )));
                };
                methods.push(MethodDescriptor {
                    name: method.name.clone(),
                    full_path: format!("/{full_name}/{}", method.name),
                    input_type,
                    output_type,
                    client_streaming: method.client_streaming,
                    server_streaming: method.server_streaming,
                });
            }
            schema.services.insert(
                full_name.clone(),
                ServiceDescriptor {
                    name: service.name.clone(),
                    full_name,
                    methods,
                },
            );
        }
    }
    Ok(schema)
}

fn register_message_ast(
    schema: &mut GrpcSchema,
    msg: &MessageAst,
    parent: &str,
) -> Result<(String, Vec<MessageAst>)> {
    let full_name = if parent.is_empty() {
        msg.name.clone()
    } else {
        format!("{parent}.{}", msg.name)
    };
    if schema.messages.contains_key(&full_name) {
        return Err(GrpcError::new(format!("重复的 message 定义 `{full_name}`")));
    }
    schema.messages.insert(
        full_name.clone(),
        MessageDescriptor {
            name: msg.name.clone(),
            full_name: full_name.clone(),
            fields: Vec::new(),
        },
    );
    let mut nested = Vec::new();
    for nested_msg in &msg.messages {
        let (name, _) = register_message_ast(schema, nested_msg, &full_name)?;
        nested.push((name, nested_msg.clone()));
    }
    // Register nested messages recursively (helper above already inserted them
    // but we need to carry names for later resolution; simply recurse now).
    fn walk(schema: &mut GrpcSchema, msg: &MessageAst, parent: &str) -> Result<()> {
        let full_name = if parent.is_empty() {
            msg.name.clone()
        } else {
            format!("{parent}.{}", msg.name)
        };
        if !schema.messages.contains_key(&full_name) {
            schema.messages.insert(
                full_name.clone(),
                MessageDescriptor {
                    name: msg.name.clone(),
                    full_name: full_name.clone(),
                    fields: Vec::new(),
                },
            );
        }
        for e in &msg.enums {
            let ename = if full_name.is_empty() {
                e.name.clone()
            } else {
                format!("{full_name}.{}", e.name)
            };
            schema.enums.insert(
                ename.clone(),
                EnumDescriptor {
                    name: e.name.clone(),
                    full_name: ename,
                    values: e.values.clone(),
                },
            );
        }
        for child in &msg.messages {
            walk(schema, child, &full_name)?;
        }
        Ok(())
    }
    let _ = nested;
    // The explicit walk covers all nested enums/messages deterministically.
    // (Top-level message was already inserted above.)
    for child in &msg.messages {
        walk(schema, child, &full_name)?;
    }
    for e in &msg.enums {
        let ename = format!("{full_name}.{}", e.name);
        schema.enums.insert(
            ename.clone(),
            EnumDescriptor {
                name: e.name.clone(),
                full_name: ename,
                values: e.values.clone(),
            },
        );
    }
    Ok((full_name, msg.messages.clone()))
}

fn register_file_symbols(schema: &mut GrpcSchema, file: &ParsedFile, package: &str) -> Result<()> {
    for msg in &file.messages {
        register_message_ast(schema, msg, package)?;
    }
    for e in &file.enums {
        let full = if package.is_empty() {
            e.name.clone()
        } else {
            format!("{package}.{}", e.name)
        };
        schema.enums.insert(
            full.clone(),
            EnumDescriptor {
                name: e.name.clone(),
                full_name: full,
                values: e.values.clone(),
            },
        );
    }
    Ok(())
}

fn resolve_message_fields(
    schema: &mut GrpcSchema,
    msg: &MessageAst,
    full_name: &str,
) -> Result<()> {
    let scope = full_name.to_string();
    let mut fields = Vec::with_capacity(msg.fields.len());
    for field in &msg.fields {
        let kind = resolve_field_type(schema, &scope, &field.type_name)?;
        fields.push(FieldDescriptor {
            name: field.name.clone(),
            json_name: field
                .json_name
                .clone()
                .unwrap_or_else(|| default_json_name(&field.name)),
            number: field.number,
            label: field.label,
            kind,
            oneof: field.oneof.clone(),
        });
    }
    if let Some(desc) = schema.messages.get_mut(full_name) {
        desc.fields = fields;
    }
    for child in &msg.messages {
        let child_full = format!("{full_name}.{}", child.name);
        resolve_message_fields(schema, child, &child_full)?;
    }
    Ok(())
}

fn resolve_field_type(schema: &GrpcSchema, scope: &str, ty: &TypeAst) -> Result<FieldKind> {
    match ty {
        TypeAst::Scalar(name) => scalar_kind(name)
            .ok_or_else(|| GrpcError::new(format!("未知标量类型 `{name}`"))),
        TypeAst::Named(name) => Ok(resolve_type(schema, scope, name)?.0),
        TypeAst::Map(key, value) => {
            let key_kind = resolve_field_type(schema, scope, key)?;
            if !matches!(
                key_kind,
                FieldKind::Int32
                    | FieldKind::Int64
                    | FieldKind::Uint32
                    | FieldKind::Uint64
                    | FieldKind::Sint32
                    | FieldKind::Sint64
                    | FieldKind::Fixed32
                    | FieldKind::Fixed64
                    | FieldKind::Sfixed32
                    | FieldKind::Sfixed64
                    | FieldKind::Bool
                    | FieldKind::String
            ) {
                return Err(GrpcError::new("proto map key 仅支持整数 / bool / string"));
            }
            let value_kind = resolve_field_type(schema, scope, value)?;
            Ok(FieldKind::Map(Box::new(key_kind), Box::new(value_kind)))
        }
    }
}

fn resolve_message(schema: &mut GrpcSchema, msg: &MessageAst, parent: &str) -> Result<()> {
    let full_name = if parent.is_empty() {
        msg.name.clone()
    } else {
        format!("{parent}.{}", msg.name)
    };
    resolve_message_fields(schema, msg, &full_name)
}

/* ----------------------------- built-in types ---------------------------- */

fn field(name: &str, number: u32, kind: FieldKind, label: FieldLabel) -> FieldDescriptor {
    FieldDescriptor {
        name: name.to_string(),
        json_name: default_json_name(name),
        number,
        label,
        kind,
        oneof: None,
    }
}

fn field_opt(name: &str, number: u32, kind: FieldKind) -> FieldDescriptor {
    field(name, number, kind, FieldLabel::Optional)
}

fn field_rep(name: &str, number: u32, kind: FieldKind) -> FieldDescriptor {
    field(name, number, kind, FieldLabel::Repeated)
}

fn message(full_name: &str, fields: Vec<FieldDescriptor>) -> (String, MessageDescriptor) {
    let name = full_name.rsplit('.').next().unwrap_or(full_name).to_string();
    (
        full_name.to_string(),
        MessageDescriptor {
            name,
            full_name: full_name.to_string(),
            fields,
        },
    )
}

fn enum_def(full_name: &str, values: &[(&str, i32)]) -> (String, EnumDescriptor) {
    let name = full_name.rsplit('.').next().unwrap_or(full_name).to_string();
    (
        full_name.to_string(),
        EnumDescriptor {
            name,
            full_name: full_name.to_string(),
            values: values.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
        },
    )
}

pub fn builtin_schema() -> GrpcSchema {
    let mut schema = GrpcSchema::default();
    schema
        .enums
        .insert("google.protobuf.NullValue".into(), enum_def("google.protobuf.NullValue", &[("NULL_VALUE", 0)]).1);
    let builtins: Vec<(&str, Vec<FieldDescriptor>)> = vec![
        ("google.protobuf.Empty", vec![]),
        (
            "google.protobuf.Timestamp",
            vec![
                field_opt("seconds", 1, FieldKind::Int64),
                field_opt("nanos", 2, FieldKind::Int32),
            ],
        ),
        (
            "google.protobuf.Duration",
            vec![
                field_opt("seconds", 1, FieldKind::Int64),
                field_opt("nanos", 2, FieldKind::Int32),
            ],
        ),
        (
            "google.protobuf.Any",
            vec![
                field_opt("type_url", 1, FieldKind::String),
                field_opt("value", 2, FieldKind::Bytes),
            ],
        ),
        (
            "google.protobuf.Struct",
            vec![field(
                "fields",
                1,
                FieldKind::Map(
                    Box::new(FieldKind::String),
                    Box::new(FieldKind::Message("google.protobuf.Value".into())),
                ),
                FieldLabel::Repeated,
            )],
        ),
        (
            "google.protobuf.Value",
            vec![
                field_opt(
                    "null_value",
                    1,
                    FieldKind::Enum("google.protobuf.NullValue".into()),
                ),
                field_opt("number_value", 2, FieldKind::Double),
                field_opt("string_value", 3, FieldKind::String),
                field_opt("bool_value", 4, FieldKind::Bool),
                field_opt(
                    "struct_value",
                    5,
                    FieldKind::Message("google.protobuf.Struct".into()),
                ),
                field_opt(
                    "list_value",
                    6,
                    FieldKind::Message("google.protobuf.ListValue".into()),
                ),
            ],
        ),
        (
            "google.protobuf.ListValue",
            vec![field_rep(
                "values",
                1,
                FieldKind::Message("google.protobuf.Value".into()),
            )],
        ),
        (
            "google.protobuf.FieldMask",
            vec![field_rep("paths", 1, FieldKind::String)],
        ),
        (
            "google.protobuf.DoubleValue",
            vec![field_opt("value", 1, FieldKind::Double)],
        ),
        (
            "google.protobuf.FloatValue",
            vec![field_opt("value", 1, FieldKind::Float)],
        ),
        (
            "google.protobuf.Int64Value",
            vec![field_opt("value", 1, FieldKind::Int64)],
        ),
        (
            "google.protobuf.UInt64Value",
            vec![field_opt("value", 1, FieldKind::Uint64)],
        ),
        (
            "google.protobuf.Int32Value",
            vec![field_opt("value", 1, FieldKind::Int32)],
        ),
        (
            "google.protobuf.UInt32Value",
            vec![field_opt("value", 1, FieldKind::Uint32)],
        ),
        (
            "google.protobuf.BoolValue",
            vec![field_opt("value", 1, FieldKind::Bool)],
        ),
        (
            "google.protobuf.StringValue",
            vec![field_opt("value", 1, FieldKind::String)],
        ),
        (
            "google.protobuf.BytesValue",
            vec![field_opt("value", 1, FieldKind::Bytes)],
        ),
        (
            "google.rpc.Status",
            vec![
                field_opt("code", 1, FieldKind::Int32),
                field_opt("message", 2, FieldKind::String),
                field_rep(
                    "details",
                    3,
                    FieldKind::Message("google.protobuf.Any".into()),
                ),
            ],
        ),
        (
            "google.rpc.ErrorInfo",
            vec![
                field_opt("reason", 1, FieldKind::String),
                field_opt("domain", 2, FieldKind::String),
                field(
                    "metadata",
                    3,
                    FieldKind::Map(Box::new(FieldKind::String), Box::new(FieldKind::String)),
                    FieldLabel::Repeated,
                ),
            ],
        ),
        (
            "google.rpc.BadRequest",
            vec![field_rep(
                "field_violations",
                1,
                FieldKind::Message("google.rpc.BadRequest.FieldViolation".into()),
            )],
        ),
        (
            "google.rpc.BadRequest.FieldViolation",
            vec![
                field_opt("field", 1, FieldKind::String),
                field_opt("description", 2, FieldKind::String),
            ],
        ),
        (
            "google.rpc.RetryInfo",
            vec![field_opt(
                "retry_delay",
                1,
                FieldKind::Message("google.protobuf.Duration".into()),
            )],
        ),
        (
            "google.rpc.QuotaFailure",
            vec![field_rep(
                "violations",
                1,
                FieldKind::Message("google.rpc.QuotaFailure.Violation".into()),
            )],
        ),
        (
            "google.rpc.QuotaFailure.Violation",
            vec![
                field_opt("subject", 1, FieldKind::String),
                field_opt("description", 2, FieldKind::String),
            ],
        ),
        (
            "google.rpc.PreconditionFailure",
            vec![field_rep(
                "violations",
                1,
                FieldKind::Message("google.rpc.PreconditionFailure.Violation".into()),
            )],
        ),
        (
            "google.rpc.PreconditionFailure.Violation",
            vec![
                field_opt("type", 1, FieldKind::String),
                field_opt("subject", 2, FieldKind::String),
                field_opt("description", 3, FieldKind::String),
            ],
        ),
        (
            "google.rpc.DebugInfo",
            vec![
                field_rep("stack_entries", 1, FieldKind::String),
                field_opt("detail", 2, FieldKind::String),
            ],
        ),
    ];
    for (name, fields) in builtins {
        let (key, desc) = message(name, fields);
        schema.messages.insert(key, desc);
    }
    schema
}

/* --------------------- FileDescriptorProto conversion -------------------- */

fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<u64> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        if *pos >= bytes.len() {
            return Err(GrpcError::new("descriptor 数据截断"));
        }
        let b = bytes[*pos];
        *pos += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err(GrpcError::new("descriptor varint 溢出"));
        }
    }
}

fn wire_fields(bytes: &[u8]) -> Result<Vec<(u32, u8, WireValue)>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let tag = read_varint(bytes, &mut pos)?;
        let number = (tag >> 3) as u32;
        let wire = (tag & 7) as u8;
        if number == 0 {
            return Err(GrpcError::new("descriptor 字段编号为 0"));
        }
        let value = match wire {
            0 => WireValue::Varint(read_varint(bytes, &mut pos)?),
            1 => {
                if pos + 8 > bytes.len() {
                    return Err(GrpcError::new("descriptor fixed64 截断"));
                }
                let v = u64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap());
                pos += 8;
                WireValue::Fixed64(v)
            }
            2 => {
                let len = read_varint(bytes, &mut pos)? as usize;
                if pos + len > bytes.len() {
                    return Err(GrpcError::new("descriptor length-delimited 截断"));
                }
                let v = bytes[pos..pos + len].to_vec();
                pos += len;
                WireValue::Bytes(v)
            }
            5 => {
                if pos + 4 > bytes.len() {
                    return Err(GrpcError::new("descriptor fixed32 截断"));
                }
                let v = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
                pos += 4;
                WireValue::Fixed32(v)
            }
            _ => return Err(GrpcError::new(format!("descriptor 不支持的 wire type {wire}"))),
        };
        out.push((number, wire, value));
    }
    Ok(out)
}

enum WireValue {
    Varint(u64),
    Fixed64(u64),
    Fixed32(u32),
    Bytes(Vec<u8>),
}

impl WireValue {
    fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            WireValue::Bytes(v) => Some(v),
            _ => None,
        }
    }
    fn as_string(&self) -> String {
        self.as_bytes()
            .map(|b| String::from_utf8_lossy(b).to_string())
            .unwrap_or_default()
    }
    fn as_u64(&self) -> u64 {
        match self {
            WireValue::Varint(v) => *v,
            WireValue::Fixed32(v) => *v as u64,
            WireValue::Fixed64(v) => *v,
            WireValue::Bytes(_) => 0,
        }
    }
}

fn field_string(fields: &[(u32, u8, WireValue)], number: u32) -> Option<String> {
    fields
        .iter()
        .find(|(n, _, _)| *n == number)
        .map(|(_, _, v)| v.as_string())
}

fn field_u64(fields: &[(u32, u8, WireValue)], number: u32) -> Option<u64> {
    fields
        .iter()
        .find(|(n, _, _)| *n == number)
        .map(|(_, _, v)| v.as_u64())
}

fn parse_field_descriptor(bytes: &[u8], oneof_names: &[String]) -> Result<FieldAst> {
    let fields = wire_fields(bytes)?;
    let name = field_string(&fields, 1).unwrap_or_default();
    let number = field_u64(&fields, 3).unwrap_or(0) as u32;
    let label_num = field_u64(&fields, 4).unwrap_or(1);
    let type_num = field_u64(&fields, 5).unwrap_or(0);
    let type_name = field_string(&fields, 6).unwrap_or_default();
    let oneof_index = field_u64(&fields, 9).map(|v| v as usize);
    let json_name = field_string(&fields, 10).filter(|s| !s.is_empty());
    let scalar = match type_num {
        1 => "double",
        2 => "float",
        3 => "int64",
        4 => "uint64",
        5 => "int32",
        6 => "fixed64",
        7 => "fixed32",
        8 => "bool",
        9 => "string",
        12 => "bytes",
        13 => "uint32",
        15 => "sfixed32",
        16 => "sfixed64",
        17 => "sint32",
        18 => "sint64",
        _ => "",
    };
    let type_ast = if !scalar.is_empty() {
        TypeAst::Scalar(scalar.to_string())
    } else {
        TypeAst::Named(type_name)
    };
    let label = match label_num {
        3 => FieldLabel::Repeated,
        2 => FieldLabel::Required,
        _ => FieldLabel::Optional,
    };
    Ok(FieldAst {
        name,
        type_name: type_ast,
        number,
        label,
        json_name,
        oneof: oneof_index.and_then(|i| oneof_names.get(i).cloned()),
    })
}

fn parse_message_descriptor(bytes: &[u8], prefix: &str) -> Result<Vec<MessageAst>> {
    let fields = wire_fields(bytes)?;
    let name = field_string(&fields, 1).unwrap_or_default();
    let full_name = if prefix.is_empty() {
        name.clone()
    } else {
        format!("{prefix}.{name}")
    };
    let mut oneof_names = Vec::new();
    for (number, _, value) in &fields {
        if *number == 8 {
            if let Some(bytes) = value.as_bytes() {
                let oneof_fields = wire_fields(bytes)?;
                oneof_names.push(field_string(&oneof_fields, 1).unwrap_or_default());
            }
        }
    }
    let mut map_entries: HashMap<String, (TypeAst, TypeAst)> = HashMap::new();
    let mut nested_messages = Vec::new();
    let mut nested_enums = Vec::new();
    for (number, _, value) in &fields {
        if *number == 3 {
            if let Some(bytes) = value.as_bytes() {
                let nested = parse_message_descriptor(bytes, &full_name)?;
                for nested_msg in nested {
                    let nested_full = format!("{full_name}.{}", nested_msg.name);
                    // Map entry? detect by fields key/value and options.map_entry.
                    let mut is_map_entry = false;
                    // parse options from raw descriptor again (field 7 inside nested descriptor)
                    let nested_fields = wire_fields(bytes)?;
                    let nested_name = field_string(&nested_fields, 1).unwrap_or_default();
                    if nested_name == nested_msg.name {
                        for (n, _, v) in &nested_fields {
                            if *n == 7 {
                                if let Some(opt_bytes) = v.as_bytes() {
                                    if let Ok(opts) = wire_fields(opt_bytes) {
                                        if field_u64(&opts, 7).unwrap_or(0) == 1 {
                                            is_map_entry = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if is_map_entry && nested_msg.fields.len() >= 2 {
                        let key_kind = ast_from_field_ast(&nested_msg.fields[0]);
                        let value_kind = ast_from_field_ast(&nested_msg.fields[1]);
                        map_entries.insert(nested_full, (key_kind, value_kind));
                    } else {
                        nested_messages.push(nested_msg);
                    }
                }
            }
        } else if *number == 4 {
            if let Some(bytes) = value.as_bytes() {
                let enum_fields = wire_fields(bytes)?;
                let ename = field_string(&enum_fields, 1).unwrap_or_default();
                let mut values = Vec::new();
                for (n, _, v) in &enum_fields {
                    if *n == 2 {
                        if let Some(val_bytes) = v.as_bytes() {
                            let vf = wire_fields(val_bytes)?;
                            let vname = field_string(&vf, 1).unwrap_or_default();
                            let vnum = field_u64(&vf, 2).unwrap_or(0) as i32;
                            values.push((vname, vnum));
                        }
                    }
                }
                nested_enums.push(EnumAst {
                    name: ename,
                    values,
                });
            }
        }
    }
    let mut msg_fields = Vec::new();
    for (number, _, value) in &fields {
        if *number == 2 {
            if let Some(bytes) = value.as_bytes() {
                let mut parsed = parse_field_descriptor(bytes, &oneof_names)?;
                if let TypeAst::Named(type_name) = &parsed.type_name {
                    let abs = if type_name.starts_with('.') {
                        type_name.trim_start_matches('.').to_string()
                    } else if prefix.is_empty() {
                        type_name.clone()
                    } else {
                        format!("{prefix}.{type_name}")
                    };
                    if let Some((key, value_kind)) = map_entries.get(&abs) {
                        parsed.type_name =
                            TypeAst::Map(Box::new(key.clone()), Box::new(value_kind.clone()));
                        parsed.label = FieldLabel::Repeated;
                        parsed.oneof = None;
                    }
                }
                msg_fields.push(parsed);
            }
        }
    }
    Ok(vec![MessageAst {
        name,
        fields: msg_fields,
        messages: nested_messages,
        enums: nested_enums,
    }])
}

fn ast_from_field_ast(field: &FieldAst) -> TypeAst {
    field.type_name.clone()
}

/// Convert one serialized `FileDescriptorProto` into a `ParsedFile` AST.
pub fn parsed_file_from_descriptor(bytes: &[u8]) -> Result<ParsedFile> {
    let fields = wire_fields(bytes)?;
    let name = field_string(&fields, 1).unwrap_or_default();
    let package = field_string(&fields, 2).unwrap_or_default();
    let mut imports = Vec::new();
    let mut messages = Vec::new();
    let mut enums = Vec::new();
    let mut services = Vec::new();
    for (number, _, value) in &fields {
        if *number == 3 {
            imports.push(value.as_string());
        } else if *number == 4 {
            if let Some(b) = value.as_bytes() {
                messages.extend(parse_message_descriptor(b, &package)?);
            }
        } else if *number == 5 {
            if let Some(b) = value.as_bytes() {
                let ef = wire_fields(b)?;
                let ename = field_string(&ef, 1).unwrap_or_default();
                let mut values = Vec::new();
                for (n, _, v) in &ef {
                    if *n == 2 {
                        if let Some(vb) = v.as_bytes() {
                            let vf = wire_fields(vb)?;
                            values.push((
                                field_string(&vf, 1).unwrap_or_default(),
                                field_u64(&vf, 2).unwrap_or(0) as i32,
                            ));
                        }
                    }
                }
                enums.push(EnumAst {
                    name: ename,
                    values,
                });
            }
        } else if *number == 6 {
            if let Some(b) = value.as_bytes() {
                let sf = wire_fields(b)?;
                let sname = field_string(&sf, 1).unwrap_or_default();
                let mut methods = Vec::new();
                for (n, _, v) in &sf {
                    if *n == 2 {
                        if let Some(mb) = v.as_bytes() {
                            let mf = wire_fields(mb)?;
                            methods.push(MethodAst {
                                name: field_string(&mf, 1).unwrap_or_default(),
                                input: field_string(&mf, 2).unwrap_or_default(),
                                output: field_string(&mf, 3).unwrap_or_default(),
                                client_streaming: field_u64(&mf, 5).unwrap_or(0) != 0,
                                server_streaming: field_u64(&mf, 6).unwrap_or(0) != 0,
                            });
                        }
                    }
                }
                services.push(ServiceAst {
                    name: sname,
                    methods,
                });
            }
        }
    }
    Ok(ParsedFile {
        name,
        package,
        imports,
        messages,
        enums,
        services,
    })
}

/// Build a schema from a batch of `FileDescriptorProto` payloads (as returned
/// by gRPC server reflection).
pub fn schema_from_file_descriptors(files: &[Vec<u8>]) -> Result<GrpcSchema> {
    let mut parsed = Vec::new();
    for bytes in files {
        parsed.push(parsed_file_from_descriptor(bytes)?);
    }
    build_schema(&parsed)
}

/// Parse proto source text directly (used by tests / embedded examples).
pub fn parse_proto_text(name: &str, text: &str) -> Result<ParsedFile> {
    Parser::new(text)?.parse_file(name)
}

pub fn schema_from_proto_text(name: &str, text: &str) -> Result<GrpcSchema> {
    let file = parse_proto_text(name, text)?;
    build_schema(&[file])
}
