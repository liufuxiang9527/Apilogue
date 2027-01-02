//! GraphQL query validation, payload building and schema introspection helpers
//! (PRO-07 / PRO-11).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Error category used by [`GraphqlError`]'s display prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphqlErrorKind {
    Syntax,
    Directive,
    Variable,
    Field,
}

/// Validation error with 1-based line / column positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlError {
    pub message: String,
    pub line: usize,
    pub column: usize,
    pub kind: GraphqlErrorKind,
}

impl GraphqlError {
    fn syntax(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            kind: GraphqlErrorKind::Syntax,
        }
    }

    fn directive(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            kind: GraphqlErrorKind::Directive,
        }
    }

    fn variable(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            kind: GraphqlErrorKind::Variable,
        }
    }

    fn field(message: impl Into<String>, line: usize, column: usize) -> Self {
        Self {
            message: message.into(),
            line,
            column,
            kind: GraphqlErrorKind::Field,
        }
    }
}

impl std::fmt::Display for GraphqlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let category = match self.kind {
            GraphqlErrorKind::Syntax => "语法",
            GraphqlErrorKind::Directive => "指令",
            GraphqlErrorKind::Variable => "变量",
            GraphqlErrorKind::Field => "字段",
        };
        write!(
            f,
            "GraphQL {category}错误：第 {} 行第 {} 列（{}）",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for GraphqlError {}

/// One argument definition of a GraphQL directive (from SDL or introspection).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlDirectiveArg {
    pub name: String,
    pub type_text: String,
    pub has_default: bool,
}

/// GraphQL directive definition retained on [`GraphqlSchema`] so executable
/// query directives can be validated.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlDirectiveDef {
    pub name: String,
    pub args: Vec<GraphqlDirectiveArg>,
    pub repeatable: bool,
    pub locations: Vec<String>,
}

/// Built-in executable directive definitions from the GraphQL specification.
pub(crate) fn builtin_graphql_directives() -> Vec<GraphqlDirectiveDef> {
    let def = |name: &str, args: Vec<(&str, &str, bool)>, repeatable: bool, locations: &[&str]| {
        GraphqlDirectiveDef {
            name: name.to_string(),
            args: args
                .into_iter()
                .map(|(name, type_text, has_default)| GraphqlDirectiveArg {
                    name: name.to_string(),
                    type_text: type_text.to_string(),
                    has_default,
                })
                .collect(),
            repeatable,
            locations: locations.iter().map(|value| value.to_string()).collect(),
        }
    };
    vec![
        def(
            "skip",
            vec![("if", "Boolean!", false)],
            false,
            &["FIELD", "FRAGMENT_SPREAD", "INLINE_FRAGMENT"],
        ),
        def(
            "include",
            vec![("if", "Boolean!", false)],
            false,
            &["FIELD", "FRAGMENT_SPREAD", "INLINE_FRAGMENT"],
        ),
        def(
            "deprecated",
            vec![("reason", "String", true)],
            false,
            &[
                "FIELD_DEFINITION",
                "ARGUMENT_DEFINITION",
                "INPUT_FIELD_DEFINITION",
                "ENUM_VALUE",
            ],
        ),
        def(
            "specifiedBy",
            vec![("url", "String!", false)],
            false,
            &["SCALAR"],
        ),
        def("oneOf", vec![], false, &["INPUT_OBJECT"]),
    ]
}

/* ----------------------------- lexer ----------------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Name(String),
    Int(String),
    Float(String),
    Str(String),
    Punct(char),
    Spread,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    tok: Tok,
    line: usize,
    column: usize,
}

fn tokenize(source: &str) -> Result<Vec<Token>, GraphqlError> {
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if c == '\r' {
            if i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 1;
            }
            line += 1;
            col = 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() || c == ',' || c == '\u{feff}' {
            col += 1;
            i += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' && chars[i] != '\r' {
                i += 1;
                col += 1;
            }
            continue;
        }
        let token_line = line;
        let token_col = col;
        if c == '.' {
            if i + 2 < chars.len() && chars[i + 1] == '.' && chars[i + 2] == '.' {
                out.push(Token {
                    tok: Tok::Spread,
                    line: token_line,
                    column: token_col,
                });
                i += 3;
                col += 3;
                continue;
            }
            return Err(GraphqlError::syntax(
                "意外的字符 `.`（Fragment spread 需要三个点 `...`）",
                line,
                col,
            ));
        }
        if c == '"' {
            if i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"' {
                // Block string.
                i += 3;
                col += 3;
                let content_start = i;
                let mut closed = false;
                let mut content = String::new();
                while i < chars.len() {
                    if chars[i] == '"'
                        && i + 2 < chars.len()
                        && chars[i + 1] == '"'
                        && chars[i + 2] == '"'
                    {
                        content = chars[content_start..i].iter().collect();
                        i += 3;
                        col += 3;
                        closed = true;
                        break;
                    }
                    if chars[i] == '\\'
                        && i + 3 < chars.len()
                        && chars[i + 1] == '"'
                        && chars[i + 2] == '"'
                        && chars[i + 3] == '"'
                    {
                        i += 4;
                        col += 4;
                        continue;
                    }
                    if chars[i] == '\n' {
                        line += 1;
                        col = 1;
                    } else {
                        col += 1;
                    }
                    i += 1;
                }
                if !closed {
                    return Err(GraphqlError::syntax(
                        "块字符串未闭合",
                        token_line,
                        token_col,
                    ));
                }
                out.push(Token {
                    tok: Tok::Str(content),
                    line: token_line,
                    column: token_col,
                });
                continue;
            }
            i += 1;
            col += 1;
            let content_start = i;
            let mut closed = false;
            let mut content = String::new();
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' {
                    content = chars[content_start..i].iter().collect();
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if ch == '\n' || ch == '\r' {
                    break;
                }
                if ch == '\\' {
                    i += 1;
                    col += 1;
                    if i < chars.len() {
                        let esc = chars[i];
                        if esc == 'u' {
                            i += 1;
                            col += 1;
                            for _ in 0..4 {
                                if i < chars.len() && chars[i].is_ascii_hexdigit() {
                                    i += 1;
                                    col += 1;
                                } else {
                                    return Err(GraphqlError::syntax(
                                        "字符串中的 \\u 转义需要 4 位十六进制数",
                                        line,
                                        col,
                                    ));
                                }
                            }
                            continue;
                        }
                        i += 1;
                        col += 1;
                    }
                    continue;
                }
                i += 1;
                col += 1;
            }
            if !closed {
                return Err(GraphqlError::syntax(
                    "字符串未闭合",
                    token_line,
                    token_col,
                ));
            }
            out.push(Token {
                tok: Tok::Str(content),
                line: token_line,
                column: token_col,
            });
            continue;
        }
        if c == '_' || c.is_ascii_alphabetic() {
            let start = i;
            i += 1;
            col += 1;
            while i < chars.len() && (chars[i] == '_' || chars[i].is_ascii_alphanumeric()) {
                i += 1;
                col += 1;
            }
            out.push(Token {
                tok: Tok::Name(chars[start..i].iter().collect()),
                line: token_line,
                column: token_col,
            });
            continue;
        }
        if c == '-' || c.is_ascii_digit() {
            let mut is_float = false;
            let number_start = i;
            i += 1;
            col += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
                col += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                is_float = true;
                i += 1;
                col += 1;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                    col += 1;
                }
            }
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                is_float = true;
                i += 1;
                col += 1;
                if i < chars.len() && (chars[i] == '+' || chars[i] == '-') {
                    i += 1;
                    col += 1;
                }
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                    col += 1;
                }
            }
            let number: String = chars[number_start..i].iter().collect();
            out.push(Token {
                tok: if is_float {
                    Tok::Float(number)
                } else {
                    Tok::Int(number)
                },
                line: token_line,
                column: token_col,
            });
            continue;
        }
        if "!$&():=@[]{|}".contains(c) {
            out.push(Token {
                tok: Tok::Punct(c),
                line: token_line,
                column: token_col,
            });
            i += 1;
            col += 1;
            continue;
        }
        return Err(GraphqlError::syntax(
            format!("意外的字符 `{c}`"),
            line,
            col,
        ));
    }
    out.push(Token {
        tok: Tok::Eof,
        line,
        column: col,
    });
    Ok(out)
}

/* ----------------------------- parser ----------------------------- */

#[derive(Clone, Debug)]
enum QueryValue {
    Variable(String),
    Int(String),
    Float(String),
    String(String),
    Boolean(bool),
    Null,
    Enum(String),
    List(Vec<QueryValue>),
    Object(Vec<(String, QueryValue)>),
}

#[derive(Clone, Debug)]
struct QueryDirectiveUse {
    name: String,
    args: Vec<(String, QueryValue)>,
    location: &'static str,
    node_id: usize,
    line: usize,
    column: usize,
}

#[derive(Clone, Debug)]
struct QueryVariableDef {
    name: String,
    type_text: String,
    has_default: bool,
    default: Option<QueryValue>,
    line: usize,
    column: usize,
}

#[derive(Clone, Debug)]
struct QueryFieldUse {
    name: String,
    alias: Option<String>,
    args: Vec<(String, QueryValue)>,
    directives: Vec<QueryDirectiveUse>,
    line: usize,
    column: usize,
    selection: Vec<QuerySelection>,
}

#[derive(Clone, Debug)]
enum QuerySelection {
    Field(QueryFieldUse),
    InlineFragment {
        type_condition: Option<String>,
        directives: Vec<QueryDirectiveUse>,
        selection: Vec<QuerySelection>,
        line: usize,
        column: usize,
    },
    FragmentSpread {
        name: String,
        directives: Vec<QueryDirectiveUse>,
        line: usize,
        column: usize,
    },
}

#[derive(Clone, Debug)]
struct QueryOperation {
    kind: String,
    name: Option<String>,
    variables: Vec<QueryVariableDef>,
    directives: Vec<QueryDirectiveUse>,
    selection: Vec<QuerySelection>,
    line: usize,
    column: usize,
}

#[derive(Clone, Debug)]
struct QueryFragmentDef {
    name: String,
    type_condition: String,
    directives: Vec<QueryDirectiveUse>,
    selection: Vec<QuerySelection>,
    line: usize,
    column: usize,
}

#[derive(Clone, Debug, Default)]
struct ParsedQueryDocument {
    directive_uses: Vec<QueryDirectiveUse>,
    operations: Vec<QueryOperation>,
    fragments: Vec<QueryFragmentDef>,
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    directive_uses: Vec<QueryDirectiveUse>,
    operations: Vec<QueryOperation>,
    fragments: Vec<QueryFragmentDef>,
    next_directive_node: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_tok(&self) -> &Tok {
        &self.peek().tok
    }

    fn bump(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn describe(t: &Tok) -> String {
        match t {
            Tok::Name(n) => format!("`{n}`"),
            Tok::Punct(c) => format!("`{c}`"),
            Tok::Spread => "`...`".into(),
            Tok::Str(_) => "字符串".into(),
            Tok::Int(_) => "整数".into(),
            Tok::Float(_) => "小数".into(),
            Tok::Eof => "文档结尾".into(),
        }
    }

    fn err_at<T>(&self, t: &Token, message: impl Into<String>) -> Result<T, GraphqlError> {
        Err(GraphqlError::syntax(message, t.line, t.column))
    }

    fn expect_punct(&mut self, c: char) -> Result<(), GraphqlError> {
        if matches!(self.peek_tok(), Tok::Punct(x) if *x == c) {
            self.bump();
            Ok(())
        } else {
            let t = self.peek().clone();
            self.err_at(
                &t,
                format!("期望 `{c}`，实际为 {}", Self::describe(&t.tok)),
            )
        }
    }

    fn expect_name(&mut self, what: &str) -> Result<String, GraphqlError> {
        if let Tok::Name(n) = self.peek_tok().clone() {
            self.bump();
            Ok(n)
        } else {
            let t = self.peek().clone();
            self.err_at(
                &t,
                format!("期望{what}，实际为 {}", Self::describe(&t.tok)),
            )
        }
    }

    fn at_punct(&self, c: char) -> bool {
        matches!(self.peek_tok(), Tok::Punct(x) if *x == c)
    }

    fn at_name(&self, name: &str) -> bool {
        matches!(self.peek_tok(), Tok::Name(x) if x == name)
    }

    fn ensure_not_eof(&self, expected: &str) -> Result<(), GraphqlError> {
        if matches!(self.peek_tok(), Tok::Eof) {
            let t = self.peek().clone();
            self.err_at(&t, format!("意外到达文档结尾，期望 {expected}"))
        } else {
            Ok(())
        }
    }

    fn parse_document(&mut self) -> Result<(), GraphqlError> {
        if matches!(self.peek_tok(), Tok::Eof) {
            let t = self.peek().clone();
            return self.err_at(&t, "查询文档为空");
        }
        let mut count = 0usize;
        while !matches!(self.peek_tok(), Tok::Eof) {
            self.parse_definition()?;
            count += 1;
        }
        if count == 0 {
            let t = self.peek().clone();
            return self.err_at(&t, "查询文档为空");
        }
        Ok(())
    }

    fn parse_definition(&mut self) -> Result<(), GraphqlError> {
        if self.at_punct('{') {
            let start = self.peek().clone();
            let selection = self.parse_selection_set()?;
            self.operations.push(QueryOperation {
                kind: "query".into(),
                name: None,
                variables: Vec::new(),
                directives: Vec::new(),
                selection,
                line: start.line,
                column: start.column,
            });
            return Ok(());
        }
        if self.at_name("query") || self.at_name("mutation") || self.at_name("subscription") {
            return self.parse_operation();
        }
        if self.at_name("fragment") {
            return self.parse_fragment();
        }
        let t = self.peek().clone();
        self.err_at(
            &t,
            format!(
                "期望 `query` / `mutation` / `subscription` / `fragment` 或 `{{`，实际为 {}",
                Self::describe(&t.tok)
            ),
        )
    }

    fn parse_operation(&mut self) -> Result<(), GraphqlError> {
        let start = self.peek().clone();
        let operation = match self.bump().tok {
            Tok::Name(name) => name,
            _ => "query".to_string(),
        };
        let location = match operation.as_str() {
            "mutation" => "MUTATION",
            "subscription" => "SUBSCRIPTION",
            _ => "QUERY",
        };
        let name = if matches!(self.peek_tok(), Tok::Name(_)) {
            match self.bump().tok {
                Tok::Name(value) => Some(value),
                _ => None,
            }
        } else {
            None
        };
        let variables = if self.at_punct('(') {
            self.parse_variable_definitions()?
        } else {
            Vec::new()
        };
        let directives = self.parse_directives(location)?;
        let selection = self.parse_selection_set()?;
        self.operations.push(QueryOperation {
            kind: operation,
            name,
            variables,
            directives,
            selection,
            line: start.line,
            column: start.column,
        });
        Ok(())
    }

    fn parse_variable_definitions(&mut self) -> Result<Vec<QueryVariableDef>, GraphqlError> {
        self.expect_punct('(')?;
        if self.at_punct(')') {
            let t = self.peek().clone();
            return self.err_at(&t, "变量定义列表不能为空");
        }
        let mut defs = Vec::new();
        while !self.at_punct(')') {
            self.ensure_not_eof("变量定义或 `)`")?;
            let dollar = self.peek().clone();
            self.expect_punct('$')?;
            let name = self.expect_name("变量名")?;
            self.expect_punct(':')?;
            let type_text = self.parse_type()?;
            let (has_default, default) = if self.at_punct('=') {
                self.bump();
                (true, Some(self.parse_value()?))
            } else {
                (false, None)
            };
            let _ = self.parse_directives("VARIABLE_DEFINITION")?;
            defs.push(QueryVariableDef {
                name,
                type_text,
                has_default,
                default,
                line: dollar.line,
                column: dollar.column,
            });
        }
        self.expect_punct(')')?;
        Ok(defs)
    }

    fn parse_type(&mut self) -> Result<String, GraphqlError> {
        let mut text = if self.at_punct('[') {
            self.bump();
            self.ensure_not_eof("类型")?;
            let inner = self.parse_type()?;
            self.expect_punct(']')?;
            format!("[{inner}]")
        } else {
            self.expect_name("类型名")?
        };
        if self.at_punct('!') {
            self.bump();
            text.push('!');
        }
        Ok(text)
    }

    fn parse_fragment(&mut self) -> Result<(), GraphqlError> {
        let start = self.peek().clone();
        self.bump(); // `fragment`
        let name = self.expect_name("Fragment 名称")?;
        if name == "on" {
            return self.err_at(
                &start,
                "Fragment 名称不能为保留字 `on`",
            );
        }
        if !self.at_name("on") {
            let t = self.peek().clone();
            return self.err_at(
                &t,
                format!("期望 `on`，实际为 {}", Self::describe(&t.tok)),
            );
        }
        self.bump();
        let type_condition = self.expect_name("类型名")?;
        let directives = self.parse_directives("FRAGMENT_DEFINITION")?;
        let selection = self.parse_selection_set()?;
        self.fragments.push(QueryFragmentDef {
            name,
            type_condition,
            directives,
            selection,
            line: start.line,
            column: start.column,
        });
        Ok(())
    }

    fn parse_selection_set(&mut self) -> Result<Vec<QuerySelection>, GraphqlError> {
        self.expect_punct('{')?;
        if self.at_punct('}') {
            let t = self.peek().clone();
            return self.err_at(&t, "Selection set 不能为空");
        }
        let mut out = Vec::new();
        while !self.at_punct('}') {
            self.ensure_not_eof("`}`")?;
            out.push(self.parse_selection()?);
        }
        self.expect_punct('}')?;
        Ok(out)
    }

    fn parse_selection(&mut self) -> Result<QuerySelection, GraphqlError> {
        if matches!(self.peek_tok(), Tok::Spread) {
            let start = self.bump();
            self.ensure_not_eof("Fragment 名称 / `on` / `{`")?;
            if self.at_name("on") {
                self.bump();
                let type_condition = Some(self.expect_name("类型名")?);
                let directives = self.parse_directives("INLINE_FRAGMENT")?;
                let selection = self.parse_selection_set()?;
                return Ok(QuerySelection::InlineFragment {
                    type_condition,
                    directives,
                    selection,
                    line: start.line,
                    column: start.column,
                });
            }
            if self.at_punct('@') {
                let directives = self.parse_directives("INLINE_FRAGMENT")?;
                let selection = self.parse_selection_set()?;
                return Ok(QuerySelection::InlineFragment {
                    type_condition: None,
                    directives,
                    selection,
                    line: start.line,
                    column: start.column,
                });
            }
            if self.at_punct('{') {
                let selection = self.parse_selection_set()?;
                return Ok(QuerySelection::InlineFragment {
                    type_condition: None,
                    directives: Vec::new(),
                    selection,
                    line: start.line,
                    column: start.column,
                });
            }
            let name = self.expect_name("Fragment 名称")?;
            let directives = self.parse_directives("FRAGMENT_SPREAD")?;
            return Ok(QuerySelection::FragmentSpread {
                name,
                directives,
                line: start.line,
                column: start.column,
            });
        }
        let start = self.peek().clone();
        let first = self.expect_name("字段名")?;
        let (alias, name) = if self.at_punct(':') {
            self.bump();
            (Some(first), self.expect_name("字段名")?)
        } else {
            (None, first)
        };
        let args = if self.at_punct('(') {
            self.parse_arguments()?
        } else {
            Vec::new()
        };
        let directives = self.parse_directives("FIELD")?;
        let selection = if self.at_punct('{') {
            self.parse_selection_set()?
        } else {
            Vec::new()
        };
        Ok(QuerySelection::Field(QueryFieldUse {
            name,
            alias,
            args,
            directives,
            line: start.line,
            column: start.column,
            selection,
        }))
    }

    fn parse_arguments(&mut self) -> Result<Vec<(String, QueryValue)>, GraphqlError> {
        self.expect_punct('(')?;
        if self.at_punct(')') {
            let t = self.peek().clone();
            return self.err_at(&t, "参数列表不能为空");
        }
        let mut args = Vec::new();
        while !self.at_punct(')') {
            self.ensure_not_eof("参数或 `)`")?;
            let name = self.expect_name("参数名")?;
            self.expect_punct(':')?;
            let value = self.parse_value()?;
            args.push((name, value));
        }
        self.expect_punct(')')?;
        Ok(args)
    }

    fn parse_directives(
        &mut self,
        location: &'static str,
    ) -> Result<Vec<QueryDirectiveUse>, GraphqlError> {
        let node_id = self.next_directive_node;
        self.next_directive_node += 1;
        let mut out = Vec::new();
        while self.at_punct('@') {
            let at = self.bump();
            let name = self.expect_name("指令名")?;
            let args = if self.at_punct('(') {
                self.parse_arguments()?
            } else {
                Vec::new()
            };
            let usage = QueryDirectiveUse {
                name,
                args,
                location,
                node_id,
                line: at.line,
                column: at.column,
            };
            self.directive_uses.push(usage.clone());
            out.push(usage);
        }
        Ok(out)
    }

    fn parse_value(&mut self) -> Result<QueryValue, GraphqlError> {
        match self.peek_tok().clone() {
            Tok::Punct('$') => {
                self.bump();
                let name = self.expect_name("变量名")?;
                Ok(QueryValue::Variable(name))
            }
            Tok::Int(raw) => {
                self.bump();
                Ok(QueryValue::Int(raw))
            }
            Tok::Float(raw) => {
                self.bump();
                Ok(QueryValue::Float(raw))
            }
            Tok::Str(raw) => {
                self.bump();
                Ok(QueryValue::String(raw))
            }
            Tok::Name(name) => {
                self.bump();
                Ok(match name.as_str() {
                    "true" => QueryValue::Boolean(true),
                    "false" => QueryValue::Boolean(false),
                    "null" => QueryValue::Null,
                    _ => QueryValue::Enum(name),
                })
            }
            Tok::Punct('[') => {
                self.bump();
                let mut items = Vec::new();
                while !self.at_punct(']') {
                    self.ensure_not_eof("`]`")?;
                    items.push(self.parse_value()?);
                }
                self.expect_punct(']')?;
                Ok(QueryValue::List(items))
            }
            Tok::Punct('{') => {
                self.bump();
                let mut fields = Vec::new();
                while !self.at_punct('}') {
                    self.ensure_not_eof("对象字段或 `}`")?;
                    let name = self.expect_name("对象字段名")?;
                    self.expect_punct(':')?;
                    let value = self.parse_value()?;
                    fields.push((name, value));
                }
                self.expect_punct('}')?;
                Ok(QueryValue::Object(fields))
            }
            other => {
                let t = self.peek().clone();
                self.err_at(
                    &t,
                    format!("期望值，实际为 {}", Self::describe(&other)),
                )
            }
        }
    }
}

fn parse_query_document(source: &str) -> Result<ParsedQueryDocument, GraphqlError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        directive_uses: Vec::new(),
        operations: Vec::new(),
        fragments: Vec::new(),
        next_directive_node: 0,
    };
    parser.parse_document()?;
    Ok(ParsedQueryDocument {
        directive_uses: parser.directive_uses,
        operations: parser.operations,
        fragments: parser.fragments,
    })
}

fn directive_named_type(type_text: &str) -> &str {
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

fn validate_query_directive_value(
    type_text: &str,
    value: &QueryValue,
    schema: Option<&GraphqlSchema>,
) -> Result<(), String> {
    if matches!(value, QueryValue::Variable(_)) {
        return Ok(());
    }
    let ty = type_text.trim();
    if let Some(inner) = ty.strip_suffix('!') {
        if matches!(value, QueryValue::Null) {
            return Err(format!("类型 `{ty}` 非空，不能为 null"));
        }
        return validate_query_directive_value(inner, value, schema);
    }
    if matches!(value, QueryValue::Null) {
        return Ok(());
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return match value {
            QueryValue::List(items) => {
                for (index, item) in items.iter().enumerate() {
                    validate_query_directive_value(inner, item, schema)
                        .map_err(|err| format!("第 {} 项：{err}", index + 1))?;
                }
                Ok(())
            }
            other => validate_query_directive_value(inner, other, schema),
        };
    }
    match ty {
        "Int" => match value {
            QueryValue::Int(_) => Ok(()),
            _ => Err("期望整数字面量".into()),
        },
        "Float" => match value {
            QueryValue::Float(_) | QueryValue::Int(_) => Ok(()),
            _ => Err("期望小数字面量（整数也可）".into()),
        },
        "String" => match value {
            QueryValue::String(_) => Ok(()),
            _ => Err("期望字符串字面量".into()),
        },
        "Boolean" => match value {
            QueryValue::Boolean(_) => Ok(()),
            _ => Err("期望布尔字面量".into()),
        },
        "ID" => match value {
            QueryValue::String(_) | QueryValue::Int(_) => Ok(()),
            _ => Err("期望字符串或整数字面量".into()),
        },
        _ => {
            let Some(schema) = schema else {
                return Err(format!("未知类型 `{ty}`"));
            };
            let Some(schema_ty) = schema_type(schema, ty) else {
                return Err(format!("Schema 中不存在类型 `{ty}`"));
            };
            match schema_ty.kind.as_str() {
                "ENUM" => match value {
                    QueryValue::Enum(name) => {
                        if schema_ty.fields.iter().any(|field| field.name == *name) {
                            Ok(())
                        } else {
                            Err(format!("枚举 `{ty}` 不包含值 `{name}`"))
                        }
                    }
                    _ => Err(format!("期望枚举 `{ty}` 的值")),
                },
                "SCALAR" => Ok(()),
                "INPUT_OBJECT" => match value {
                    QueryValue::Object(fields) => {
                        let mut seen: Vec<&str> = Vec::new();
                        for (field_name, field_value) in fields {
                            if seen.contains(&field_name.as_str()) {
                                return Err(format!("输入对象 `{ty}` 字段 `{field_name}` 重复"));
                            }
                            seen.push(field_name);
                            let Some(field_def) =
                                schema_ty.fields.iter().find(|f| f.name == *field_name)
                            else {
                                return Err(format!(
                                    "输入对象 `{ty}` 不存在字段 `{field_name}`"
                                ));
                            };
                            validate_query_directive_value(
                                &field_def.type_text,
                                field_value,
                                Some(schema),
                            )
                            .map_err(|err| format!("字段 `{field_name}`：{err}"))?;
                        }
                        for field_def in &schema_ty.fields {
                            let required = field_def.type_text.trim().ends_with('!')
                                && !field_def.has_default;
                            if required
                                && !fields.iter().any(|(name, _)| name == &field_def.name)
                            {
                                return Err(format!(
                                    "输入对象 `{ty}` 缺少必填字段 `{}`（类型 {}）",
                                    field_def.name, field_def.type_text
                                ));
                            }
                        }
                        if schema_ty.is_one_of {
                            if fields.len() != 1 {
                                return Err(format!(
                                    "oneOf 输入对象 `{ty}` 必须且只能提供一个字段（实际 {} 个）",
                                    fields.len()
                                ));
                            }
                            if matches!(fields[0].1, QueryValue::Null) {
                                return Err(format!(
                                    "oneOf 输入对象 `{ty}` 字段 `{}` 不能为 null",
                                    fields[0].0
                                ));
                            }
                        }
                        Ok(())
                    }
                    _ => Err(format!("期望输入对象 `{ty}` 值 {{ ... }}")),
                },
                other => Err(format!("类型 `{ty}`（{other}）不能作为指令参数类型")),
            }
        }
    }
}

fn merged_directive_defs(schema: Option<&GraphqlSchema>) -> Vec<GraphqlDirectiveDef> {
    let mut defs = builtin_graphql_directives();
    if let Some(schema) = schema {
        for directive in &schema.directives {
            if let Some(existing) = defs.iter_mut().find(|def| def.name == directive.name) {
                *existing = directive.clone();
            } else {
                defs.push(directive.clone());
            }
        }
    }
    defs
}

fn validate_query_directives(
    uses: &[QueryDirectiveUse],
    schema: Option<&GraphqlSchema>,
) -> Result<(), GraphqlError> {
    let defs = merged_directive_defs(schema);
    let mut non_repeatable_seen: BTreeMap<(usize, String), usize> = BTreeMap::new();
    for usage in uses {
        let Some(def) = defs.iter().find(|def| def.name == usage.name) else {
            if schema.is_some() {
                return Err(GraphqlError::directive(
                    format!("未知指令 `@{}`（未在 Schema 中定义）", usage.name),
                    usage.line,
                    usage.column,
                ));
            }
            continue;
        };
        if !def.locations.iter().any(|loc| loc == usage.location) {
            return Err(GraphqlError::directive(
                format!(
                    "指令 `@{}` 不能用于 `{}`（允许位置：{}）",
                    usage.name,
                    usage.location,
                    def.locations.join(" | ")
                ),
                usage.line,
                usage.column,
            ));
        }
        if !def.repeatable {
            let count = non_repeatable_seen
                .entry((usage.node_id, usage.name.clone()))
                .or_insert(0);
            if *count > 0 {
                return Err(GraphqlError::directive(
                    format!(
                        "指令 `@{}` 未声明 repeatable，同一位置不可重复使用",
                        usage.name
                    ),
                    usage.line,
                    usage.column,
                ));
            }
            *count += 1;
        }
        let mut seen_args: Vec<&str> = Vec::new();
        for (arg_name, value) in &usage.args {
            if seen_args.contains(&arg_name.as_str()) {
                return Err(GraphqlError::directive(
                    format!("指令 `@{}` 参数 `{arg_name}` 重复", usage.name),
                    usage.line,
                    usage.column,
                ));
            }
            seen_args.push(arg_name);
            let Some(arg_def) = def.args.iter().find(|arg| arg.name == *arg_name) else {
                return Err(GraphqlError::directive(
                    format!("指令 `@{}` 不支持参数 `{arg_name}`", usage.name),
                    usage.line,
                    usage.column,
                ));
            };
            validate_query_directive_value(&arg_def.type_text, value, schema).map_err(|err| {
                GraphqlError::directive(
                    format!(
                        "指令 `@{}` 参数 `{arg_name}` 类型不匹配（期望 {}）：{err}",
                        usage.name, arg_def.type_text
                    ),
                    usage.line,
                    usage.column,
                )
            })?;
        }
        for arg_def in &def.args {
            let required = arg_def.type_text.trim().ends_with('!') && !arg_def.has_default;
            if required && !usage.args.iter().any(|(name, _)| name == &arg_def.name) {
                return Err(GraphqlError::directive(
                    format!(
                        "指令 `@{}` 缺少必填参数 `{}`（类型 {}）",
                        usage.name, arg_def.name, arg_def.type_text
                    ),
                    usage.line,
                    usage.column,
                ));
            }
        }
    }
    Ok(())
}

fn collect_value_variables(value: &QueryValue, out: &mut BTreeSet<String>) {
    match value {
        QueryValue::Variable(name) => {
            out.insert(name.clone());
        }
        QueryValue::List(items) => {
            for item in items {
                collect_value_variables(item, out);
            }
        }
        QueryValue::Object(fields) => {
            for (_, field_value) in fields {
                collect_value_variables(field_value, out);
            }
        }
        _ => {}
    }
}

fn collect_directive_variables(directives: &[QueryDirectiveUse], out: &mut BTreeSet<String>) {
    for usage in directives {
        for (_, value) in &usage.args {
            collect_value_variables(value, out);
        }
    }
}

fn collect_selection_variables(
    selections: &[QuerySelection],
    fragments: &[QueryFragmentDef],
    visited_fragments: &mut BTreeSet<String>,
    out: &mut BTreeSet<String>,
) {
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => {
                for (_, value) in &field.args {
                    collect_value_variables(value, out);
                }
                collect_directive_variables(&field.directives, out);
                collect_selection_variables(
                    &field.selection,
                    fragments,
                    visited_fragments,
                    out,
                );
            }
            QuerySelection::InlineFragment {
                directives,
                selection,
                ..
            } => {
                collect_directive_variables(directives, out);
                collect_selection_variables(selection, fragments, visited_fragments, out);
            }
            QuerySelection::FragmentSpread {
                name, directives, ..
            } => {
                collect_directive_variables(directives, out);
                if !visited_fragments.insert(name.clone()) {
                    continue;
                }
                if let Some(fragment) = fragments.iter().find(|fragment| fragment.name == *name) {
                    collect_directive_variables(&fragment.directives, out);
                    collect_selection_variables(
                        &fragment.selection,
                        fragments,
                        visited_fragments,
                        out,
                    );
                }
            }
        }
    }
}

fn collect_selection_fragment_spreads(
    selections: &[QuerySelection],
    out: &mut BTreeSet<String>,
) {
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => {
                collect_selection_fragment_spreads(&field.selection, out);
            }
            QuerySelection::InlineFragment { selection, .. } => {
                collect_selection_fragment_spreads(selection, out);
            }
            QuerySelection::FragmentSpread { name, .. } => {
                out.insert(name.clone());
            }
        }
    }
}

fn collect_reachable_fragments(
    name: &str,
    fragments: &[QueryFragmentDef],
    used: &mut BTreeSet<String>,
) {
    if !used.insert(name.to_string()) {
        return;
    }
    let Some(fragment) = fragments.iter().find(|fragment| fragment.name == name) else {
        return;
    };
    let mut direct = BTreeSet::new();
    collect_selection_fragment_spreads(&fragment.selection, &mut direct);
    for child in direct {
        collect_reachable_fragments(&child, fragments, used);
    }
}

fn detect_fragment_cycle(
    name: &str,
    fragments: &[QueryFragmentDef],
    stack: &mut Vec<String>,
    done: &mut BTreeSet<String>,
) -> Result<(), GraphqlError> {
    if done.contains(name) {
        return Ok(());
    }
    if let Some(pos) = stack.iter().position(|entry| entry == name) {
        let mut chain: Vec<String> = stack[pos..].to_vec();
        chain.push(name.to_string());
        let fragment = fragments
            .iter()
            .find(|fragment| fragment.name == name)
            .expect("cycle node exists");
        return Err(GraphqlError::field(
            format!("Fragment 循环引用：{}", chain.join(" → ")),
            fragment.line,
            fragment.column,
        ));
    }
    stack.push(name.to_string());
    if let Some(fragment) = fragments.iter().find(|fragment| fragment.name == name) {
        let mut direct = BTreeSet::new();
        collect_selection_fragment_spreads(&fragment.selection, &mut direct);
        for child in direct {
            detect_fragment_cycle(&child, fragments, stack, done)?;
        }
    }
    stack.pop();
    done.insert(name.to_string());
    Ok(())
}

fn validate_fragment_spreads_exist(parsed: &ParsedQueryDocument) -> Result<(), GraphqlError> {
    fn walk(
        selections: &[QuerySelection],
        fragments: &[QueryFragmentDef],
    ) -> Result<(), GraphqlError> {
        for selection in selections {
            match selection {
                QuerySelection::Field(field) => {
                    walk(&field.selection, fragments)?;
                }
                QuerySelection::InlineFragment { selection, .. } => {
                    walk(selection, fragments)?;
                }
                QuerySelection::FragmentSpread {
                    name,
                    line,
                    column,
                    ..
                } => {
                    if !fragments.iter().any(|fragment| fragment.name == *name) {
                        return Err(GraphqlError::field(
                            format!("未知 Fragment `...{name}`"),
                            *line,
                            *column,
                        ));
                    }
                }
            }
        }
        Ok(())
    }
    for op in &parsed.operations {
        walk(&op.selection, &parsed.fragments)?;
    }
    for fragment in &parsed.fragments {
        walk(&fragment.selection, &parsed.fragments)?;
    }
    Ok(())
}

/// GraphQL spec 5.5.1: fragment names are unique, fragments must not spread
/// themselves directly or transitively, and every fragment must be used by at
/// least one operation.
fn validate_fragment_definitions(parsed: &ParsedQueryDocument) -> Result<(), GraphqlError> {
    let mut seen = BTreeSet::new();
    for fragment in &parsed.fragments {
        if !seen.insert(fragment.name.clone()) {
            return Err(GraphqlError::field(
                format!("Fragment 名称 `{}` 重复定义", fragment.name),
                fragment.line,
                fragment.column,
            ));
        }
    }
    let mut done = BTreeSet::new();
    for fragment in &parsed.fragments {
        let mut stack = Vec::new();
        detect_fragment_cycle(&fragment.name, &parsed.fragments, &mut stack, &mut done)?;
    }
    let mut used = BTreeSet::new();
    for op in &parsed.operations {
        let mut direct = BTreeSet::new();
        collect_selection_fragment_spreads(&op.selection, &mut direct);
        for name in direct {
            collect_reachable_fragments(&name, &parsed.fragments, &mut used);
        }
    }
    for fragment in &parsed.fragments {
        if !used.contains(&fragment.name) {
            return Err(GraphqlError::field(
                format!("Fragment `{}` 未被任何操作使用", fragment.name),
                fragment.line,
                fragment.column,
            ));
        }
    }
    Ok(())
}

fn query_values_equal(left: &QueryValue, right: &QueryValue) -> bool {
    match (left, right) {
        (QueryValue::Variable(a), QueryValue::Variable(b)) => a == b,
        (QueryValue::Int(a), QueryValue::Int(b))
        | (QueryValue::Float(a), QueryValue::Float(b))
        | (QueryValue::String(a), QueryValue::String(b)) => a == b,
        (QueryValue::Null, QueryValue::Null) => true,
        (QueryValue::Boolean(a), QueryValue::Boolean(b)) => a == b,
        (QueryValue::Enum(a), QueryValue::Enum(b)) => a == b,
        (QueryValue::List(a), QueryValue::List(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(left, right)| query_values_equal(left, right))
        }
        (QueryValue::Object(a), QueryValue::Object(b)) => {
            if a.len() != b.len() {
                return false;
            }
            let mut used = vec![false; b.len()];
            for (a_name, a_value) in a {
                let Some(index) = b.iter().enumerate().position(|(index, (b_name, b_value))| {
                    !used[index] && b_name == a_name && query_values_equal(a_value, b_value)
                }) else {
                    return false;
                };
                used[index] = true;
            }
            true
        }
        _ => false,
    }
}

fn query_args_equal(
    left: &[(String, QueryValue)],
    right: &[(String, QueryValue)],
) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut used = vec![false; right.len()];
    for (left_name, left_value) in left {
        let Some(index) = right
            .iter()
            .enumerate()
            .position(|(index, (right_name, right_value))| {
                !used[index]
                    && right_name == left_name
                    && query_values_equal(left_value, right_value)
            })
        else {
            return false;
        };
        used[index] = true;
    }
    true
}

fn collect_merge_fields<'a>(
    selections: &'a [QuerySelection],
    fragments: &'a [QueryFragmentDef],
    parent_type: Option<String>,
    visited_fragments: &mut BTreeSet<String>,
    out: &mut Vec<(&'a QueryFieldUse, Option<String>)>,
) {
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => out.push((field, parent_type.clone())),
            QuerySelection::InlineFragment {
                type_condition,
                selection,
                ..
            } => {
                let next = type_condition.clone().or_else(|| parent_type.clone());
                collect_merge_fields(selection, fragments, next, visited_fragments, out);
            }
            QuerySelection::FragmentSpread { name, .. } => {
                if !visited_fragments.insert(name.clone()) {
                    continue;
                }
                if let Some(fragment) = fragments.iter().find(|fragment| fragment.name == *name) {
                    collect_merge_fields(
                        &fragment.selection,
                        fragments,
                        Some(fragment.type_condition.clone()),
                        visited_fragments,
                        out,
                    );
                }
            }
        }
    }
}

fn parent_types_mutually_exclusive(
    schema: Option<&GraphqlSchema>,
    left: Option<&str>,
    right: Option<&str>,
) -> bool {
    let (Some(left), Some(right)) = (left, right) else {
        return false;
    };
    if left == right {
        return false;
    }
    if let Some(schema) = schema {
        let (Some(left_ty), Some(right_ty)) =
            (schema_type(schema, left), schema_type(schema, right))
        else {
            return false;
        };
        left_ty.kind == "OBJECT" && right_ty.kind == "OBJECT"
    } else {
        true
    }
}

fn field_return_type(
    schema: &GraphqlSchema,
    field: &QueryFieldUse,
    origin: Option<&str>,
) -> Option<String> {
    if field.name == "__typename" {
        return Some("String!".to_string());
    }
    let parent = schema_type(schema, origin?)?;
    let field_def = parent
        .fields
        .iter()
        .find(|item| item.name == field.name)?;
    Some(field_def.type_text.clone())
}

fn schema_named_type_is_composite(schema: &GraphqlSchema, name: &str) -> bool {
    schema_type(schema, name)
        .is_some_and(|ty| matches!(ty.kind.as_str(), "OBJECT" | "INTERFACE" | "UNION"))
}

/// Compare GraphQL type wrappers (`!` / `[]`) and leaf named types for
/// SameResponseShape. Distinct composite types are allowed to overlap through
/// their sub-selections.
fn graphql_response_shape_compatible(
    schema: &GraphqlSchema,
    left: &str,
    right: &str,
) -> Result<(), String> {
    let left = left.trim();
    let right = right.trim();
    let left_non_null = left.strip_suffix('!');
    let right_non_null = right.strip_suffix('!');
    match (left_non_null, right_non_null) {
        (Some(left_inner), Some(right_inner)) => {
            return graphql_response_shape_compatible(schema, left_inner, right_inner);
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(format!(
                "类型 `{left}` 与 `{right}` 的非空修饰不一致"
            ));
        }
        (None, None) => {}
    }
    let left_list = left
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'));
    let right_list = right
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'));
    match (left_list, right_list) {
        (Some(left_inner), Some(right_inner)) => {
            return graphql_response_shape_compatible(schema, left_inner, right_inner);
        }
        (Some(_), None) | (None, Some(_)) => {
            return Err(format!("类型 `{left}` 与 `{right}` 的列表包装不一致"));
        }
        (None, None) => {}
    }
    if left == right {
        return Ok(());
    }
    let left_composite = schema_named_type_is_composite(schema, left);
    let right_composite = schema_named_type_is_composite(schema, right);
    if left_composite && right_composite {
        return Ok(());
    }
    if left_composite != right_composite {
        return Err(format!(
            "类型 `{left}` 与 `{right}` 的返回形状不一致（复合类型与标量 / 枚举）"
        ));
    }
    Err(format!("标量 / 枚举类型 `{left}` 与 `{right}` 不一致"))
}

fn validate_pair_response_shape(
    schema: &GraphqlSchema,
    left: &QueryFieldUse,
    left_origin: Option<&str>,
    right: &QueryFieldUse,
    right_origin: Option<&str>,
    response_key: &str,
) -> Result<(), GraphqlError> {
    let (Some(left_type), Some(right_type)) = (
        field_return_type(schema, left, left_origin),
        field_return_type(schema, right, right_origin),
    ) else {
        return Ok(());
    };
    graphql_response_shape_compatible(schema, &left_type, &right_type).map_err(|detail| {
        GraphqlError::field(
            format!(
                "响应名 `{response_key}` 冲突：字段 `{}` 与 `{}` 返回类型不兼容：{detail}",
                left.name, right.name
            ),
            right.line,
            right.column,
        )
    })
}

fn merged_field_child_type(
    schema: Option<&GraphqlSchema>,
    group: &[(&QueryFieldUse, Option<String>)],
) -> Option<String> {
    let schema = schema?;
    let (field, origin) = group.first()?;
    let return_type = field_return_type(schema, field, origin.as_deref())?;
    Some(directive_named_type(&return_type).to_string())
}

/// GraphQL spec 5.3.2 (simplified FieldsInSetCanMerge): fields sharing a
/// response name must select the same field with identical arguments, coherent
/// sub-selections, and recursively mergeable child selection sets. Fields under
/// distinct concrete object parent types are mutually exclusive.
fn validate_selection_merges(
    schema: Option<&GraphqlSchema>,
    parent_type: Option<&str>,
    selections: &[QuerySelection],
    fragments: &[QueryFragmentDef],
) -> Result<(), GraphqlError> {
    let mut fields = Vec::new();
    let mut visited_fragments = BTreeSet::new();
    collect_merge_fields(
        selections,
        fragments,
        parent_type.map(str::to_string),
        &mut visited_fragments,
        &mut fields,
    );
    let mut groups: BTreeMap<String, Vec<(&QueryFieldUse, Option<String>)>> = BTreeMap::new();
    for (field, origin) in fields {
        let response_key = field
            .alias
            .clone()
            .unwrap_or_else(|| field.name.clone());
        groups.entry(response_key).or_default().push((field, origin));
    }
    for (response_key, group) in &groups {
        let mut all_exclusive = group.len() >= 2;
        for i in 0..group.len() {
            for j in (i + 1)..group.len() {
                let (left, left_origin) = &group[i];
                let (right, right_origin) = &group[j];
                if let Some(schema) = schema {
                    validate_pair_response_shape(
                        schema,
                        left,
                        left_origin.as_deref(),
                        right,
                        right_origin.as_deref(),
                        response_key,
                    )?;
                }
                let exclusive = parent_types_mutually_exclusive(
                    schema,
                    left_origin.as_deref(),
                    right_origin.as_deref(),
                );
                if !exclusive {
                    all_exclusive = false;
                    if left.name != right.name {
                        return Err(GraphqlError::field(
                            format!(
                                "响应名 `{response_key}` 冲突：字段 `{}` 与 `{}` 别名相同",
                                left.name, right.name
                            ),
                            right.line,
                            right.column,
                        ));
                    }
                    if !query_args_equal(&left.args, &right.args) {
                        return Err(GraphqlError::field(
                            format!(
                                "字段 `{}` 使用相同响应名 `{response_key}` 但参数不一致",
                                left.name
                            ),
                            right.line,
                            right.column,
                        ));
                    }
                    if left.selection.is_empty() != right.selection.is_empty() {
                        return Err(GraphqlError::field(
                            format!(
                                "字段 `{}` 使用相同响应名 `{response_key}` 但子选择不一致",
                                left.name
                            ),
                            right.line,
                            right.column,
                        ));
                    }
                }
            }
        }
        if all_exclusive {
            continue;
        }
        let merged: Vec<QuerySelection> = group
            .iter()
            .flat_map(|(field, _)| field.selection.iter().cloned())
            .collect();
        if !merged.is_empty() {
            let child_parent = merged_field_child_type(schema, group);
            validate_selection_merges(
                schema,
                child_parent.as_deref(),
                &merged,
                fragments,
            )?;
        }
    }
    Ok(())
}

fn operation_root_type_name<'a>(
    schema: &'a GraphqlSchema,
    op: &QueryOperation,
) -> Option<&'a str> {
    match op.kind.as_str() {
        "mutation" => schema
            .mutation_type
            .as_deref()
            .or_else(|| schema_type(schema, "Mutation").map(|ty| ty.name.as_str())),
        "subscription" => schema
            .subscription_type
            .as_deref()
            .or_else(|| schema_type(schema, "Subscription").map(|ty| ty.name.as_str())),
        _ => schema
            .query_type
            .as_deref()
            .or_else(|| schema_type(schema, "Query").map(|ty| ty.name.as_str())),
    }
}

fn validate_query_merges(
    parsed: &ParsedQueryDocument,
    schema: Option<&GraphqlSchema>,
) -> Result<(), GraphqlError> {
    for op in &parsed.operations {
        let root = schema
            .and_then(|schema| operation_root_type_name(schema, op))
            .map(str::to_string);
        validate_selection_merges(
            schema,
            root.as_deref(),
            &op.selection,
            &parsed.fragments,
        )?;
    }
    Ok(())
}

struct QueryVariableUsage {
    name: String,
    line: usize,
    column: usize,
}

fn collect_value_variable_uses(
    value: &QueryValue,
    line: usize,
    column: usize,
    out: &mut Vec<QueryVariableUsage>,
) {
    match value {
        QueryValue::Variable(name) => out.push(QueryVariableUsage {
            name: name.clone(),
            line,
            column,
        }),
        QueryValue::List(items) => {
            for item in items {
                collect_value_variable_uses(item, line, column, out);
            }
        }
        QueryValue::Object(fields) => {
            for (_, field_value) in fields {
                collect_value_variable_uses(field_value, line, column, out);
            }
        }
        _ => {}
    }
}

fn collect_directive_variable_uses(
    directives: &[QueryDirectiveUse],
    out: &mut Vec<QueryVariableUsage>,
) {
    for usage in directives {
        for (_, value) in &usage.args {
            collect_value_variable_uses(value, usage.line, usage.column, out);
        }
    }
}

fn collect_selection_variable_uses(
    selections: &[QuerySelection],
    fragments: &[QueryFragmentDef],
    visited_fragments: &mut BTreeSet<String>,
    out: &mut Vec<QueryVariableUsage>,
) {
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => {
                for (_, value) in &field.args {
                    collect_value_variable_uses(value, field.line, field.column, out);
                }
                collect_directive_variable_uses(&field.directives, out);
                collect_selection_variable_uses(
                    &field.selection,
                    fragments,
                    visited_fragments,
                    out,
                );
            }
            QuerySelection::InlineFragment {
                directives,
                selection,
                ..
            } => {
                collect_directive_variable_uses(directives, out);
                collect_selection_variable_uses(selection, fragments, visited_fragments, out);
            }
            QuerySelection::FragmentSpread {
                name, directives, ..
            } => {
                collect_directive_variable_uses(directives, out);
                if !visited_fragments.insert(name.clone()) {
                    continue;
                }
                if let Some(fragment) = fragments.iter().find(|fragment| fragment.name == *name) {
                    collect_directive_variable_uses(&fragment.directives, out);
                    collect_selection_variable_uses(
                        &fragment.selection,
                        fragments,
                        visited_fragments,
                        out,
                    );
                }
            }
        }
    }
}

fn value_contains_variable(value: &QueryValue) -> bool {
    match value {
        QueryValue::Variable(_) => true,
        QueryValue::List(items) => items.iter().any(value_contains_variable),
        QueryValue::Object(fields) => fields.iter().any(|(_, value)| value_contains_variable(value)),
        _ => false,
    }
}

fn validate_plain_variable_definitions(
    parsed: &ParsedQueryDocument,
) -> Result<(), GraphqlError> {
    for op in &parsed.operations {
        let mut seen = BTreeSet::new();
        for def in &op.variables {
            if !seen.insert(def.name.as_str()) {
                return Err(GraphqlError::variable(
                    format!("变量 `${}` 重复定义", def.name),
                    def.line,
                    def.column,
                ));
            }
            if def
                .default
                .as_ref()
                .is_some_and(value_contains_variable)
            {
                return Err(GraphqlError::variable(
                    format!("变量 `${}` 的默认值不能引用变量", def.name),
                    def.line,
                    def.column,
                ));
            }
        }
    }
    Ok(())
}

/// GraphQL spec 5.2.1.1 / 5.2.2 / 5.2.3.1: operation names must be unique,
/// anonymous operations must be alone, and subscriptions must have exactly one
/// non-introspection root field.
fn validate_operation_definitions(parsed: &ParsedQueryDocument) -> Result<(), GraphqlError> {
    let multiple = parsed.operations.len() > 1;
    let mut names = BTreeSet::new();
    for op in &parsed.operations {
        if let Some(name) = &op.name {
            if !names.insert(name.as_str()) {
                return Err(GraphqlError::field(
                    format!("操作名称「{name}」重复定义"),
                    op.line,
                    op.column,
                ));
            }
        } else if multiple {
            return Err(GraphqlError::field(
                "匿名操作必须单独存在（文档包含多个操作）",
                op.line,
                op.column,
            ));
        }
        if op.kind == "subscription" {
            let mut visited = BTreeSet::new();
            let mut fields = Vec::new();
            collect_merge_fields(
                &op.selection,
                &parsed.fragments,
                None,
                &mut visited,
                &mut fields,
            );
            let mut seen_responses = BTreeSet::new();
            let mut roots = Vec::new();
            for (field, _) in fields {
                let response = field
                    .alias
                    .clone()
                    .unwrap_or_else(|| field.name.clone());
                if seen_responses.insert(response) {
                    roots.push(field);
                }
            }
            if roots.len() != 1 {
                return Err(GraphqlError::field(
                    format!("订阅操作只能包含一个根字段（实际 {} 个）", roots.len()),
                    op.line,
                    op.column,
                ));
            }
            if roots[0].name.starts_with("__") {
                return Err(GraphqlError::field(
                    format!("订阅根字段 `{}` 不能是内省字段", roots[0].name),
                    roots[0].line,
                    roots[0].column,
                ));
            }
        }
    }
    Ok(())
}

fn check_query_value_input_fields(
    value: &QueryValue,
    kind: GraphqlErrorKind,
    line: usize,
    column: usize,
) -> Result<(), GraphqlError> {
    match value {
        QueryValue::List(items) => {
            for item in items {
                check_query_value_input_fields(item, kind, line, column)?;
            }
        }
        QueryValue::Object(fields) => {
            let mut seen = BTreeSet::new();
            for (name, field_value) in fields {
                if !seen.insert(name.as_str()) {
                    let message = format!("输入对象字段 `{name}` 重复");
                    return Err(match kind {
                        GraphqlErrorKind::Variable => GraphqlError::variable(message, line, column),
                        GraphqlErrorKind::Directive => {
                            GraphqlError::directive(message, line, column)
                        }
                        _ => GraphqlError::field(message, line, column),
                    });
                }
                check_query_value_input_fields(field_value, kind, line, column)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_selection_uniqueness(selections: &[QuerySelection]) -> Result<(), GraphqlError> {
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => {
                let mut seen = BTreeSet::new();
                for (arg_name, value) in &field.args {
                    if !seen.insert(arg_name.as_str()) {
                        return Err(GraphqlError::field(
                            format!("字段 `{}` 参数 `{arg_name}` 重复", field.name),
                            field.line,
                            field.column,
                        ));
                    }
                    check_query_value_input_fields(
                        value,
                        GraphqlErrorKind::Field,
                        field.line,
                        field.column,
                    )?;
                }
                validate_selection_uniqueness(&field.selection)?;
            }
            QuerySelection::InlineFragment { selection, .. } => {
                validate_selection_uniqueness(selection)?;
            }
            QuerySelection::FragmentSpread { .. } => {}
        }
    }
    Ok(())
}

/// Argument names and input object fields must be unique even when no schema is
/// loaded (GraphQL spec 5.4.2 / 5.6.3).
fn validate_argument_and_input_uniqueness(
    parsed: &ParsedQueryDocument,
) -> Result<(), GraphqlError> {
    for op in &parsed.operations {
        for def in &op.variables {
            if let Some(default) = &def.default {
                check_query_value_input_fields(
                    default,
                    GraphqlErrorKind::Variable,
                    def.line,
                    def.column,
                )?;
            }
        }
        validate_selection_uniqueness(&op.selection)?;
    }
    for fragment in &parsed.fragments {
        validate_selection_uniqueness(&fragment.selection)?;
    }
    for usage in &parsed.directive_uses {
        if usage.location == "VARIABLE_DEFINITION"
            && usage
                .args
                .iter()
                .any(|(_, value)| value_contains_variable(value))
        {
            return Err(GraphqlError::variable(
                "变量定义上的指令参数不能引用变量",
                usage.line,
                usage.column,
            ));
        }
        let mut seen = BTreeSet::new();
        for (arg_name, value) in &usage.args {
            if !seen.insert(arg_name.as_str()) {
                return Err(GraphqlError::directive(
                    format!("指令 `@{}` 参数 `{arg_name}` 重复", usage.name),
                    usage.line,
                    usage.column,
                ));
            }
            check_query_value_input_fields(
                value,
                GraphqlErrorKind::Directive,
                usage.line,
                usage.column,
            )?;
        }
    }
    Ok(())
}

/// GraphQL spec 5.8.2 / 5.8.3: every variable used by an operation (including
/// through fragments) must be defined, and every defined variable must be used
/// by that operation or by a fragment it transitively spreads.
fn validate_operation_variable_usages(
    parsed: &ParsedQueryDocument,
) -> Result<(), GraphqlError> {
    for op in &parsed.operations {
        let mut usages = Vec::new();
        collect_directive_variable_uses(&op.directives, &mut usages);
        let mut visited_usage_fragments = BTreeSet::new();
        collect_selection_variable_uses(
            &op.selection,
            &parsed.fragments,
            &mut visited_usage_fragments,
            &mut usages,
        );
        for usage in usages {
            if !op.variables.iter().any(|def| def.name == usage.name) {
                return Err(GraphqlError::variable(
                    format!("未定义变量 `${}`", usage.name),
                    usage.line,
                    usage.column,
                ));
            }
        }

        let mut used = BTreeSet::new();
        collect_directive_variables(&op.directives, &mut used);
        let mut visited_fragments = BTreeSet::new();
        collect_selection_variables(
            &op.selection,
            &parsed.fragments,
            &mut visited_fragments,
            &mut used,
        );
        for def in &op.variables {
            if !used.contains(&def.name) {
                return Err(GraphqlError::variable(
                    format!("变量 `${}` 未被使用", def.name),
                    def.line,
                    def.column,
                ));
            }
        }
    }
    Ok(())
}

/// Validate a GraphQL executable document (query / mutation / subscription /
/// fragment definitions). Returns the first syntax or built-in directive error
/// with its position.
pub fn validate_graphql_query(source: &str) -> Result<(), GraphqlError> {
    let parsed = parse_query_document(source)?;
    validate_fragment_spreads_exist(&parsed)?;
    validate_operation_definitions(&parsed)?;
    validate_query_directives(&parsed.directive_uses, None)?;
    validate_fragment_definitions(&parsed)?;
    validate_plain_variable_definitions(&parsed)?;
    validate_query_merges(&parsed, None)?;
    validate_operation_variable_usages(&parsed)?;
    validate_argument_and_input_uniqueness(&parsed)
}

fn validate_variable_type_name(type_text: &str, schema: &GraphqlSchema) -> Result<(), String> {
    let name = directive_named_type(type_text);
    if matches!(name, "Int" | "Float" | "String" | "Boolean" | "ID") {
        return Ok(());
    }
    let Some(schema_ty) = schema_type(schema, name) else {
        return Err(format!("Schema 中不存在类型 `{name}`"));
    };
    match schema_ty.kind.as_str() {
        "SCALAR" | "ENUM" | "INPUT_OBJECT" => Ok(()),
        other => Err(format!(
            "类型 `{name}`（{other}）不能作为变量类型，必须是输入类型"
        )),
    }
}

fn validate_variable_definitions(
    defs: &[QueryVariableDef],
    schema: &GraphqlSchema,
) -> Result<(), GraphqlError> {
    let mut seen: Vec<&str> = Vec::new();
    for def in defs {
        if seen.contains(&def.name.as_str()) {
            return Err(GraphqlError::variable(
                format!("变量 `${}` 重复定义", def.name),
                def.line,
                def.column,
            ));
        }
        seen.push(&def.name);
        validate_variable_type_name(&def.type_text, schema).map_err(|err| {
            GraphqlError::variable(
                format!(
                    "变量 `${}` 类型无效（{}）：{err}",
                    def.name, def.type_text
                ),
                def.line,
                def.column,
            )
        })?;
        if let Some(default) = &def.default {
            if matches!(default, QueryValue::Variable(_)) {
                return Err(GraphqlError::variable(
                    format!("变量 `${}` 的默认值不能引用变量", def.name),
                    def.line,
                    def.column,
                ));
            }
            validate_query_directive_value(&def.type_text, default, Some(schema)).map_err(
                |err| {
                    GraphqlError::variable(
                        format!(
                            "变量 `${}` 默认值类型不匹配（期望 {}）：{err}",
                            def.name, def.type_text
                        ),
                        def.line,
                        def.column,
                    )
                },
            )?;
        }
    }
    Ok(())
}

fn variable_type_compatible(
    var_type: &str,
    expected_type: &str,
    var_has_default: bool,
) -> bool {
    let var_type = var_type.trim();
    let expected_type = expected_type.trim();
    if let Some(expected_inner) = expected_type.strip_suffix('!') {
        if let Some(var_inner) = var_type.strip_suffix('!') {
            return variable_type_compatible(var_inner, expected_inner, var_has_default);
        }
        if var_has_default {
            return variable_type_compatible(var_type, expected_inner, var_has_default);
        }
        return false;
    }
    if let Some(var_inner) = var_type.strip_suffix('!') {
        return variable_type_compatible(var_inner, expected_type, var_has_default);
    }
    let expected_list = expected_type
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'));
    let var_list = var_type
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'));
    match (expected_list, var_list) {
        (Some(e), Some(v)) => variable_type_compatible(v, e, var_has_default),
        (Some(_), None) | (None, Some(_)) => false,
        (None, None) => expected_type == var_type,
    }
}

fn validate_value_variables(
    value: &QueryValue,
    expected_type: &str,
    vars: &[QueryVariableDef],
    schema: &GraphqlSchema,
    line: usize,
    column: usize,
) -> Result<(), GraphqlError> {
    match value {
        QueryValue::Variable(name) => {
            let Some(def) = vars.iter().find(|def| def.name == *name) else {
                return Err(GraphqlError::field(
                    format!("未定义变量 `${name}`"),
                    line,
                    column,
                ));
            };
            if !variable_type_compatible(&def.type_text, expected_type, def.has_default) {
                return Err(GraphqlError::field(
                    format!(
                        "变量 `${name}` 的类型 `{}` 不能用于期望 `{expected_type}` 的位置",
                        def.type_text
                    ),
                    line,
                    column,
                ));
            }
            Ok(())
        }
        QueryValue::List(items) => {
            let inner_type = expected_type.trim().trim_end_matches('!');
            if let Some(inner) = inner_type
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
            {
                for item in items {
                    validate_value_variables(item, inner, vars, schema, line, column)?;
                }
            } else {
                for item in items {
                    validate_value_variables(item, expected_type, vars, schema, line, column)?;
                }
            }
            Ok(())
        }
        QueryValue::Object(fields) => {
            let base = directive_named_type(expected_type);
            if let Some(schema_ty) = schema_type(schema, base) {
                if schema_ty.kind == "INPUT_OBJECT" {
                    for (_field_name, field_value) in fields {
                        if let Some(field_def) =
                            schema_ty.fields.iter().find(|f| f.name == *_field_name)
                        {
                            validate_value_variables(
                                field_value,
                                &field_def.type_text,
                                vars,
                                schema,
                                line,
                                column,
                            )?;
                        }
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn validate_directive_variable_usages(
    directives: &[QueryDirectiveUse],
    vars: &[QueryVariableDef],
    schema: &GraphqlSchema,
) -> Result<(), GraphqlError> {
    let defs = merged_directive_defs(Some(schema));
    for usage in directives {
        let Some(def) = defs.iter().find(|def| def.name == usage.name) else {
            continue;
        };
        for (arg_name, value) in &usage.args {
            let Some(arg_def) = def.args.iter().find(|arg| arg.name == *arg_name) else {
                continue;
            };
            validate_value_variables(
                value,
                &arg_def.type_text,
                vars,
                schema,
                usage.line,
                usage.column,
            )
            .map_err(|err| {
                GraphqlError::directive(
                    format!("指令 `@{}` 参数 `{arg_name}`：{}", usage.name, err.message),
                    usage.line,
                    usage.column,
                )
            })?;
        }
    }
    Ok(())
}

fn validate_field_arguments(
    field_def: &GraphqlSchemaField,
    field: &QueryFieldUse,
    vars: &[QueryVariableDef],
    schema: &GraphqlSchema,
) -> Result<(), GraphqlError> {
    let mut seen: Vec<&str> = Vec::new();
    for (arg_name, value) in &field.args {
        if seen.contains(&arg_name.as_str()) {
            return Err(GraphqlError::field(
                format!("字段 `{}` 参数 `{arg_name}` 重复", field.name),
                field.line,
                field.column,
            ));
        }
        seen.push(arg_name);
        let Some(arg_def) = field_def.args.iter().find(|arg| arg.name == *arg_name) else {
            return Err(GraphqlError::field(
                format!("字段 `{}` 不支持参数 `{arg_name}`", field.name),
                field.line,
                field.column,
            ));
        };
        validate_query_directive_value(&arg_def.type_text, value, Some(schema)).map_err(
            |err| {
                GraphqlError::field(
                    format!(
                        "字段 `{}` 参数 `{arg_name}` 类型不匹配（期望 {}）：{err}",
                        field.name, arg_def.type_text
                    ),
                    field.line,
                    field.column,
                )
            },
        )?;
        validate_value_variables(
            value,
            &arg_def.type_text,
            vars,
            schema,
            field.line,
            field.column,
        )?;
    }
    for arg_def in &field_def.args {
        let required = arg_def.type_text.trim().ends_with('!') && !arg_def.has_default;
        if required && !field.args.iter().any(|(name, _)| name == &arg_def.name) {
            return Err(GraphqlError::field(
                format!(
                    "字段 `{}` 缺少必填参数 `{}`（类型 {}）",
                    field.name, arg_def.name, arg_def.type_text
                ),
                field.line,
                field.column,
            ));
        }
    }
    Ok(())
}

fn is_composite_schema_type(ty: &GraphqlSchemaType) -> bool {
    matches!(ty.kind.as_str(), "OBJECT" | "INTERFACE" | "UNION")
}

fn possible_concrete_types<'a>(
    schema: &'a GraphqlSchema,
    ty: &GraphqlSchemaType,
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    match ty.kind.as_str() {
        "OBJECT" => {
            out.insert(ty.name.clone());
        }
        "UNION" => {
            out.extend(ty.possible_types.iter().cloned());
        }
        "INTERFACE" => {
            out.extend(ty.possible_types.iter().cloned());
            for other in &schema.types {
                if other.kind == "OBJECT"
                    && other.interfaces.iter().any(|name| name == &ty.name)
                {
                    out.insert(other.name.clone());
                }
            }
        }
        _ => {}
    }
    out
}

/// A fragment type condition must overlap the parent type's possible object
/// types (GraphQL spec 5.5.2.3).
fn fragment_type_condition_overlaps(
    schema: &GraphqlSchema,
    parent_type_name: &str,
    condition_type_name: &str,
) -> bool {
    if parent_type_name == condition_type_name {
        return true;
    }
    let Some(parent) = schema_type(schema, parent_type_name) else {
        return false;
    };
    let Some(condition) = schema_type(schema, condition_type_name) else {
        return false;
    };
    if !is_composite_schema_type(parent) || !is_composite_schema_type(condition) {
        return false;
    }
    let parent_types = possible_concrete_types(schema, parent);
    let condition_types = possible_concrete_types(schema, condition);
    !parent_types.is_disjoint(&condition_types)
}

fn validate_selection_list(
    schema: &GraphqlSchema,
    parent_type_name: &str,
    selections: &[QuerySelection],
    vars: &[QueryVariableDef],
    fragments: &[QueryFragmentDef],
    visited_fragments: &mut Vec<String>,
) -> Result<(), GraphqlError> {
    let parent_ty = schema_type(schema, parent_type_name);
    for selection in selections {
        match selection {
            QuerySelection::Field(field) => {
                if field.name == "__typename" {
                    continue;
                }
                let Some(parent_ty) = parent_ty else {
                    return Err(GraphqlError::field(
                        format!("Schema 中不存在类型 `{parent_type_name}`"),
                        field.line,
                        field.column,
                    ));
                };
                let Some(field_def) = parent_ty.fields.iter().find(|f| f.name == field.name) else {
                    return Err(GraphqlError::field(
                        format!("类型 `{}` 不存在字段 `{}`", parent_ty.name, field.name),
                        field.line,
                        field.column,
                    ));
                };
                validate_field_arguments(field_def, field, vars, schema)?;
                validate_directive_variable_usages(&field.directives, vars, schema)?;
                let base = directive_named_type(&field_def.type_text);
                let is_composite = schema_type(schema, base)
                    .is_some_and(|ty| matches!(ty.kind.as_str(), "OBJECT" | "INTERFACE" | "UNION"));
                if is_composite && field.selection.is_empty() {
                    return Err(GraphqlError::field(
                        format!(
                            "字段 `{}` 返回类型 `{}` 需要选择子字段",
                            field.name, field_def.type_text
                        ),
                        field.line,
                        field.column,
                    ));
                }
                if !is_composite && !field.selection.is_empty() {
                    return Err(GraphqlError::field(
                        format!(
                            "字段 `{}` 返回类型 `{}` 不能选择子字段",
                            field.name, field_def.type_text
                        ),
                        field.line,
                        field.column,
                    ));
                }
                if is_composite && !field.selection.is_empty() {
                    validate_selection_list(
                        schema,
                        base,
                        &field.selection,
                        vars,
                        fragments,
                        visited_fragments,
                    )?;
                }
            }
            QuerySelection::InlineFragment {
                type_condition,
                directives,
                selection,
                line,
                column,
            } => {
                validate_directive_variable_usages(directives, vars, schema)?;
                let target = match type_condition {
                    Some(type_name) => {
                        let Some(condition_ty) = schema_type(schema, type_name) else {
                            return Err(GraphqlError::field(
                                format!("Schema 中不存在类型 `{type_name}`"),
                                *line,
                                *column,
                            ));
                        };
                        if !is_composite_schema_type(condition_ty) {
                            return Err(GraphqlError::field(
                                format!(
                                    "Fragment 类型条件 `{type_name}` 必须是对象 / 接口 / 联合类型"
                                ),
                                *line,
                                *column,
                            ));
                        }
                        if !fragment_type_condition_overlaps(
                            schema,
                            parent_type_name,
                            type_name,
                        ) {
                            return Err(GraphqlError::field(
                                format!(
                                    "Fragment 类型条件 `{type_name}` 与父类型 `{parent_type_name}` 不兼容"
                                ),
                                *line,
                                *column,
                            ));
                        }
                        type_name.as_str()
                    }
                    None => parent_type_name,
                };
                validate_selection_list(
                    schema,
                    target,
                    selection,
                    vars,
                    fragments,
                    visited_fragments,
                )?;
            }
            QuerySelection::FragmentSpread {
                name,
                directives,
                line,
                column,
            } => {
                validate_directive_variable_usages(directives, vars, schema)?;
                let Some(fragment) = fragments.iter().find(|f| f.name == *name) else {
                    return Err(GraphqlError::field(
                        format!("未知 Fragment `...{name}`"),
                        *line,
                        *column,
                    ));
                };
                if visited_fragments.iter().any(|visited| visited == name) {
                    continue;
                }
                let Some(condition_ty) = schema_type(schema, &fragment.type_condition) else {
                    return Err(GraphqlError::field(
                        format!(
                            "Fragment `{name}` 的类型条件 `{}` 在 Schema 中不存在",
                            fragment.type_condition
                        ),
                        fragment.line,
                        fragment.column,
                    ));
                };
                if !is_composite_schema_type(condition_ty) {
                    return Err(GraphqlError::field(
                        format!(
                            "Fragment `{name}` 的类型条件 `{}` 必须是对象 / 接口 / 联合类型",
                            fragment.type_condition
                        ),
                        fragment.line,
                        fragment.column,
                    ));
                }
                if !fragment_type_condition_overlaps(
                    schema,
                    parent_type_name,
                    &fragment.type_condition,
                ) {
                    return Err(GraphqlError::field(
                        format!(
                            "Fragment `{name}` 的类型条件 `{}` 与父类型 `{parent_type_name}` 不兼容",
                            fragment.type_condition
                        ),
                        *line,
                        *column,
                    ));
                }
                validate_directive_variable_usages(&fragment.directives, vars, schema)?;
                visited_fragments.push(name.clone());
                validate_selection_list(
                    schema,
                    &fragment.type_condition,
                    &fragment.selection,
                    vars,
                    fragments,
                    visited_fragments,
                )?;
                visited_fragments.pop();
            }
        }
    }
    Ok(())
}

fn validate_query_selections(
    parsed: &ParsedQueryDocument,
    schema: &GraphqlSchema,
) -> Result<(), GraphqlError> {
    for op in &parsed.operations {
        let root = match op.kind.as_str() {
            "mutation" => schema
                .mutation_type
                .as_deref()
                .or_else(|| schema_type(schema, "Mutation").map(|ty| ty.name.as_str())),
            "subscription" => schema
                .subscription_type
                .as_deref()
                .or_else(|| schema_type(schema, "Subscription").map(|ty| ty.name.as_str())),
            _ => schema
                .query_type
                .as_deref()
                .or_else(|| schema_type(schema, "Query").map(|ty| ty.name.as_str())),
        };
        let Some(root) = root else {
            return Err(GraphqlError::field(
                format!("Schema 缺少 {} 根类型", op.kind),
                op.line,
                op.column,
            ));
        };
        validate_directive_variable_usages(&op.directives, &op.variables, schema)?;
        let mut visited_fragments = Vec::new();
        validate_selection_list(
            schema,
            root,
            &op.selection,
            &op.variables,
            &parsed.fragments,
            &mut visited_fragments,
        )?;
    }
    Ok(())
}

fn synthetic_schema_field(name: &str, type_text: &str) -> GraphqlSchemaField {
    GraphqlSchemaField {
        name: name.into(),
        description: String::new(),
        type_text: type_text.into(),
        args_text: String::new(),
        args: Vec::new(),
        has_default: false,
    }
}

fn synthetic_schema_arg(name: &str, type_text: &str, has_default: bool) -> GraphqlSchemaField {
    GraphqlSchemaField {
        name: name.into(),
        description: String::new(),
        type_text: type_text.into(),
        args_text: String::new(),
        args: Vec::new(),
        has_default,
    }
}

fn synthetic_field_with_arg(
    name: &str,
    type_text: &str,
    arg_name: &str,
    arg_type: &str,
) -> GraphqlSchemaField {
    let mut field = synthetic_schema_field(name, type_text);
    field.args = vec![synthetic_schema_arg(arg_name, arg_type, true)];
    field.args_text = format!("{arg_name}: {arg_type} = false");
    field
}

fn synthetic_enum_type(name: &str, values: &[&str]) -> GraphqlSchemaType {
    GraphqlSchemaType {
        name: name.into(),
        kind: "ENUM".into(),
        description: String::new(),
        fields: values
            .iter()
            .map(|value| synthetic_schema_field(value, "enum"))
            .collect(),
        interfaces: Vec::new(),
        possible_types: Vec::new(),
        is_one_of: false,
    }
}

fn synthetic_object_type(name: &str, fields: Vec<GraphqlSchemaField>) -> GraphqlSchemaType {
    GraphqlSchemaType {
        name: name.into(),
        kind: "OBJECT".into(),
        description: String::new(),
        fields,
        interfaces: Vec::new(),
        possible_types: Vec::new(),
        is_one_of: false,
    }
}

fn introspection_schema_types() -> Vec<GraphqlSchemaType> {
    vec![
        synthetic_object_type(
            "__Schema",
            vec![
                synthetic_schema_field("description", "String"),
                synthetic_schema_field("types", "[__Type!]!"),
                synthetic_schema_field("queryType", "__Type!"),
                synthetic_schema_field("mutationType", "__Type"),
                synthetic_schema_field("subscriptionType", "__Type"),
                synthetic_schema_field("directives", "[__Directive!]!"),
            ],
        ),
        synthetic_object_type(
            "__Type",
            vec![
                synthetic_schema_field("kind", "__TypeKind!"),
                synthetic_schema_field("name", "String"),
                synthetic_schema_field("description", "String"),
                synthetic_schema_field("specifiedByURL", "String"),
                synthetic_schema_field("specifiedByUrl", "String"),
                synthetic_schema_field("isOneOf", "Boolean"),
                synthetic_field_with_arg(
                    "fields",
                    "[__Field!]",
                    "includeDeprecated",
                    "Boolean",
                ),
                synthetic_schema_field("interfaces", "[__Type!]"),
                synthetic_schema_field("possibleTypes", "[__Type!]"),
                synthetic_field_with_arg(
                    "enumValues",
                    "[__EnumValue!]",
                    "includeDeprecated",
                    "Boolean",
                ),
                synthetic_field_with_arg(
                    "inputFields",
                    "[__InputValue!]",
                    "includeDeprecated",
                    "Boolean",
                ),
                synthetic_schema_field("ofType", "__Type"),
            ],
        ),
        synthetic_object_type(
            "__Field",
            vec![
                synthetic_schema_field("name", "String!"),
                synthetic_schema_field("description", "String"),
                synthetic_field_with_arg(
                    "args",
                    "[__InputValue!]!",
                    "includeDeprecated",
                    "Boolean",
                ),
                synthetic_schema_field("type", "__Type!"),
                synthetic_schema_field("isDeprecated", "Boolean!"),
                synthetic_schema_field("deprecationReason", "String"),
            ],
        ),
        synthetic_object_type(
            "__InputValue",
            vec![
                synthetic_schema_field("name", "String!"),
                synthetic_schema_field("description", "String"),
                synthetic_schema_field("type", "__Type!"),
                synthetic_schema_field("defaultValue", "String"),
                synthetic_schema_field("isDeprecated", "Boolean!"),
                synthetic_schema_field("deprecationReason", "String"),
            ],
        ),
        synthetic_object_type(
            "__EnumValue",
            vec![
                synthetic_schema_field("name", "String!"),
                synthetic_schema_field("description", "String"),
                synthetic_schema_field("isDeprecated", "Boolean!"),
                synthetic_schema_field("deprecationReason", "String"),
            ],
        ),
        synthetic_object_type(
            "__Directive",
            vec![
                synthetic_schema_field("name", "String!"),
                synthetic_schema_field("description", "String"),
                synthetic_schema_field("isRepeatable", "Boolean!"),
                synthetic_schema_field("locations", "[__DirectiveLocation!]!"),
                synthetic_field_with_arg(
                    "args",
                    "[__InputValue!]!",
                    "includeDeprecated",
                    "Boolean",
                ),
            ],
        ),
        synthetic_enum_type(
            "__TypeKind",
            &[
                "SCALAR",
                "OBJECT",
                "INTERFACE",
                "UNION",
                "ENUM",
                "INPUT_OBJECT",
                "LIST",
                "NON_NULL",
            ],
        ),
        synthetic_enum_type(
            "__DirectiveLocation",
            &[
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
            ],
        ),
    ]
}

/// Validation-only schema augmentation: add the spec introspection types and
/// attach `__schema` / `__type` meta-fields to the query root type. Introspection
/// types are skipped from stored schema models, so without this standard
/// introspection queries would fail schema validation.
fn schema_with_introspection(schema: &GraphqlSchema) -> GraphqlSchema {
    let mut augmented = schema.clone();
    let query_root = schema
        .query_type
        .clone()
        .or_else(|| schema.types.iter().find(|t| t.name == "Query").map(|t| t.name.clone()));
    for ty in introspection_schema_types() {
        if !augmented.types.iter().any(|existing| existing.name == ty.name) {
            augmented.types.push(ty);
        }
    }
    if let Some(root_name) = query_root {
        if let Some(root) = augmented.types.iter_mut().find(|ty| ty.name == root_name) {
            if !root.fields.iter().any(|field| field.name == "__schema") {
                root.fields.push(synthetic_schema_field("__schema", "__Schema!"));
            }
            if !root.fields.iter().any(|field| field.name == "__type") {
                let mut field = synthetic_schema_field("__type", "__Type");
                field.args = vec![synthetic_schema_arg("name", "String!", false)];
                field.args_text = "name: String!".into();
                root.fields.push(field);
            }
        }
    }
    augmented
}

/// Validate an executable GraphQL document including directive definitions and
/// variable definitions from the loaded schema (introspection or SDL).
pub fn validate_graphql_query_with_schema(
    source: &str,
    schema: &GraphqlSchema,
) -> Result<(), GraphqlError> {
    let parsed = parse_query_document(source)?;
    let validation_schema = schema_with_introspection(schema);
    validate_fragment_spreads_exist(&parsed)?;
    validate_operation_definitions(&parsed)?;
    validate_query_directives(&parsed.directive_uses, Some(&validation_schema))?;
    validate_fragment_definitions(&parsed)?;
    for op in &parsed.operations {
        validate_variable_definitions(&op.variables, &validation_schema)?;
    }
    validate_query_selections(&parsed, &validation_schema)?;
    validate_query_merges(&parsed, Some(&validation_schema))?;
    validate_operation_variable_usages(&parsed)?;
    validate_argument_and_input_uniqueness(&parsed)
}

/// Validate the GraphQL Variables editor: empty or a JSON object.
pub fn validate_graphql_variables(text: &str) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(_)) => Ok(()),
        Ok(_) => Err("Variables 必须是 JSON 对象（{ ... }）".into()),
        Err(err) => {
            let raw = err.to_string();
            let detail = raw.split(" at line ").next().unwrap_or(&raw);
            Err(format!(
                "Variables JSON 语法错误：第 {} 行第 {} 列（{}）",
                err.line(),
                err.column(),
                detail
            ))
        }
    }
}

fn json_value_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "布尔值",
        Value::Number(_) => "数字",
        Value::String(_) => "字符串",
        Value::Array(_) => "数组",
        Value::Object(_) => "对象",
    }
}

fn validate_json_int(value: &Value) -> Result<(), String> {
    if let Some(number) = value.as_i64() {
        if (i32::MIN as i64..=i32::MAX as i64).contains(&number) {
            return Ok(());
        }
        return Err("超出 32 位整数范围".into());
    }
    if value.as_u64().is_some() {
        return Err("超出 32 位整数范围".into());
    }
    Err(format!("期望整数（实际为{}）", json_value_kind(value)))
}

fn validate_json_variable_value(
    type_text: &str,
    value: &Value,
    schema: &GraphqlSchema,
) -> Result<(), String> {
    let ty = type_text.trim();
    if let Some(inner) = ty.strip_suffix('!') {
        if value.is_null() {
            return Err(format!("类型 `{ty}` 非空，不能为 null"));
        }
        return validate_json_variable_value(inner, value, schema);
    }
    if value.is_null() {
        return Ok(());
    }
    if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return match value {
            Value::Array(items) => {
                for (index, item) in items.iter().enumerate() {
                    validate_json_variable_value(inner, item, schema)
                        .map_err(|err| format!("第 {} 项：{err}", index + 1))?;
                }
                Ok(())
            }
            other => validate_json_variable_value(inner, other, schema),
        };
    }
    match ty {
        "Int" => validate_json_int(value),
        "Float" => {
            if value.is_number() {
                Ok(())
            } else {
                Err(format!("期望数字（实际为{}）", json_value_kind(value)))
            }
        }
        "String" => {
            if value.is_string() {
                Ok(())
            } else {
                Err(format!("期望字符串（实际为{}）", json_value_kind(value)))
            }
        }
        "Boolean" => {
            if value.is_boolean() {
                Ok(())
            } else {
                Err(format!("期望布尔值（实际为{}）", json_value_kind(value)))
            }
        }
        "ID" => {
            if value.is_string() {
                Ok(())
            } else if value.is_number() {
                validate_json_int(value).map_err(|err| format!("ID 必须为字符串或整数字符串：{err}"))
            } else {
                Err(format!(
                    "期望字符串或整数 ID（实际为{}）",
                    json_value_kind(value)
                ))
            }
        }
        _ => {
            let Some(schema_ty) = schema_type(schema, ty) else {
                return Err(format!("Schema 中不存在类型 `{ty}`"));
            };
            match schema_ty.kind.as_str() {
                "SCALAR" => Ok(()),
                "ENUM" => {
                    let Some(text) = value.as_str() else {
                        return Err(format!(
                            "期望枚举 `{ty}` 的字符串值（实际为{}）",
                            json_value_kind(value)
                        ));
                    };
                    if schema_ty.fields.iter().any(|field| field.name == text) {
                        Ok(())
                    } else {
                        Err(format!("枚举 `{ty}` 不包含值 `{text}`"))
                    }
                }
                "INPUT_OBJECT" => {
                    let Value::Object(map) = value else {
                        return Err(format!(
                            "期望输入对象 `{ty}` 值 {{ ... }}（实际为{}）",
                            json_value_kind(value)
                        ));
                    };
                    for (field_name, field_value) in map {
                        let Some(field_def) =
                            schema_ty.fields.iter().find(|f| f.name == *field_name)
                        else {
                            return Err(format!(
                                "输入对象 `{ty}` 不存在字段 `{field_name}`"
                            ));
                        };
                        validate_json_variable_value(&field_def.type_text, field_value, schema)
                            .map_err(|err| format!("字段 `{field_name}`：{err}"))?;
                    }
                    for field_def in &schema_ty.fields {
                        let required =
                            field_def.type_text.trim().ends_with('!') && !field_def.has_default;
                        if required && !map.contains_key(&field_def.name) {
                            return Err(format!(
                                "输入对象 `{ty}` 缺少必填字段 `{}`（类型 {}）",
                                field_def.name, field_def.type_text
                            ));
                        }
                    }
                    if schema_ty.is_one_of {
                        if map.len() != 1 {
                            return Err(format!(
                                "oneOf 输入对象 `{ty}` 必须且只能提供一个字段（实际 {} 个）",
                                map.len()
                            ));
                        }
                        let (field_name, field_value) = map.iter().next().unwrap();
                        if field_value.is_null() {
                            return Err(format!(
                                "oneOf 输入对象 `{ty}` 字段 `{field_name}` 不能为 null"
                            ));
                        }
                    }
                    Ok(())
                }
                other => Err(format!("类型 `{ty}`（{other}）不能作为变量类型")),
            }
        }
    }
}

/// Validate the Variables JSON object against the operation's variable
/// definitions in `query` and the loaded schema (types, required variables,
/// defaults, lists, enums and input objects).
pub fn validate_graphql_variables_with_schema(
    query: &str,
    variables: &str,
    schema: &GraphqlSchema,
) -> Result<(), String> {
    validate_graphql_variables(variables)?;
    let parsed = match parse_query_document(query) {
        Ok(parsed) => parsed,
        // Query syntax errors are reported by the query validator.
        Err(_) => return Ok(()),
    };
    if parsed.operations.is_empty() {
        return Ok(());
    }
    let trimmed = variables.trim();
    let map = if trimmed.is_empty() {
        serde_json::Map::new()
    } else {
        let value: Value = serde_json::from_str(trimmed)
            .map_err(|err| format!("Variables JSON 语法错误：{err}"))?;
        match value {
            Value::Object(map) => map,
            _ => return Ok(()),
        }
    };
    let single_operation = parsed.operations.len() == 1;
    for op in &parsed.operations {
        for def in &op.variables {
            match map.get(&def.name) {
                Some(value) => {
                    validate_json_variable_value(&def.type_text, value, schema).map_err(
                        |err| {
                            format!(
                                "Variables 类型错误：变量 `${}`（{}）：{err}",
                                def.name, def.type_text
                            )
                        },
                    )?;
                }
                None if single_operation
                    && !def.has_default
                    && def.type_text.trim().ends_with('!') =>
                {
                    return Err(format!(
                        "Variables 缺少必填变量 `${}`（类型 {}）",
                        def.name, def.type_text
                    ));
                }
                None => {}
            }
        }
    }
    Ok(())
}

/// Validate the query + variables and build the GraphQL HTTP JSON payload
/// (`{"query":"…","variables":{…}}`). An empty variables editor omits the
/// `variables` key.
pub fn graphql_payload(query: &str, variables: &str) -> Result<String, String> {
    validate_graphql_query(query).map_err(|err| err.to_string())?;
    validate_graphql_variables(variables)?;
    let mut object = serde_json::Map::new();
    object.insert("query".into(), Value::String(query.to_string()));
    let vars = variables.trim();
    if !vars.is_empty() {
        let value: Value =
            serde_json::from_str(vars).map_err(|err| format!("Variables JSON 语法错误：{err}"))?;
        object.insert("variables".into(), value);
    }
    serde_json::to_string(&Value::Object(object))
        .map_err(|err| format!("无法序列化 GraphQL 请求体：{err}"))
}

/* ----------------------------- introspection ----------------------------- */

/// Standard introspection query used by the "拉取 Schema" action (PRO-11).
pub const GRAPHQL_INTROSPECTION_QUERY: &str = r#"query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types { ...FullType }
  }
}
fragment FullType on __Type {
  kind
  name
  description
  fields(includeDeprecated: true) {
    name
    description
    args { ...InputValue }
    type { ...TypeRef }
    isDeprecated
    deprecationReason
  }
  inputFields { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) {
    name
    description
    isDeprecated
    deprecationReason
  }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue {
  name
  description
  type { ...TypeRef }
  defaultValue
}
fragment TypeRef on __Type {
  kind
  name
  ofType {
    kind
    name
    ofType {
      kind
      name
      ofType {
        kind
        name
        ofType {
          kind
          name
          ofType {
            kind
            name
            ofType {
              kind
              name
            }
          }
        }
      }
    }
  }
}"#;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlSchema {
    pub query_type: Option<String>,
    pub mutation_type: Option<String>,
    pub subscription_type: Option<String>,
    pub types: Vec<GraphqlSchemaType>,
    pub directives: Vec<GraphqlDirectiveDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlSchemaType {
    pub name: String,
    pub kind: String,
    pub description: String,
    pub fields: Vec<GraphqlSchemaField>,
    /// Interfaces implemented by an OBJECT / INTERFACE type (`implements A & B`).
    pub interfaces: Vec<String>,
    /// Union members / possible object types (SDL union, introspection possibleTypes).
    pub possible_types: Vec<String>,
    /// `@oneOf` input object (SDL / introspection `isOneOf`).
    pub is_one_of: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlSchemaField {
    pub name: String,
    pub description: String,
    pub type_text: String,
    pub args_text: String,
    /// Structured argument definitions for object / interface fields.
    pub args: Vec<GraphqlSchemaField>,
    /// Whether an input field / argument declares a default value.
    pub has_default: bool,
}

/// Suggested field shown in the schema timeline / hint strip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlFieldHint {
    pub type_name: String,
    pub field_name: String,
    pub signature: String,
    pub description: String,
    pub has_args: bool,
}

fn format_type_ref(value: &Value) -> String {
    let kind = value.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "NON_NULL" => format!(
            "{}!",
            value
                .get("ofType")
                .map(format_type_ref)
                .unwrap_or_else(|| "?".into())
        ),
        "LIST" => format!(
            "[{}]",
            value
                .get("ofType")
                .map(format_type_ref)
                .unwrap_or_else(|| "?".into())
        ),
        _ => value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string(),
    }
}

/// Parse a GraphQL introspection response into a compact schema model.
pub fn parse_graphql_introspection(value: &Value) -> Result<GraphqlSchema, String> {
    let schema = value
        .pointer("/data/__schema")
        .or_else(|| value.get("__schema"));
    let Some(schema) = schema else {
        let errors = value
            .get("errors")
            .and_then(Value::as_array)
            .map(|errors| {
                errors
                    .iter()
                    .filter_map(|e| e.get("message").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("；")
            })
            .filter(|text| !text.is_empty());
        return Err(match errors {
            Some(message) => format!("GraphQL 响应包含错误：{message}"),
            None => "响应不是有效的 GraphQL introspection 结果（缺少 data.__schema）".into(),
        });
    };
    let name_of = |key: &str| -> Option<String> {
        schema
            .get(key)
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let mut types = Vec::new();
    if let Some(arr) = schema.get("types").and_then(Value::as_array) {
        for t in arr {
            let name = t
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() || name.starts_with("__") {
                continue;
            }
            let kind = t
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let description = t
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mut fields = Vec::new();
            if let Some(arr) = t
                .get("fields")
                .and_then(Value::as_array)
                .or_else(|| t.get("inputFields").and_then(Value::as_array))
            {
                for f in arr {
                    let fname = f
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if fname.is_empty() {
                        continue;
                    }
                    let type_text = f
                        .get("type")
                        .map(format_type_ref)
                        .unwrap_or_else(|| "?".into());
                    let args: Vec<GraphqlSchemaField> = f
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|args| {
                            args.iter()
                                .filter_map(|a| {
                                    let an = a
                                        .get("name")
                                        .and_then(Value::as_str)?
                                        .trim()
                                        .to_string();
                                    if an.is_empty() {
                                        return None;
                                    }
                                    let at = a
                                        .get("type")
                                        .map(format_type_ref)
                                        .unwrap_or_else(|| "?".into());
                                    Some(GraphqlSchemaField {
                                        name: an,
                                        description: a
                                            .get("description")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_string(),
                                        type_text: at,
                                        args_text: String::new(),
                                        args: Vec::new(),
                                        has_default: a
                                            .get("defaultValue")
                                            .is_some_and(|value| !value.is_null()),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let args_text = args
                        .iter()
                        .map(|a| format!("{}: {}", a.name, a.type_text))
                        .collect::<Vec<_>>()
                        .join(", ");
                    fields.push(GraphqlSchemaField {
                        name: fname,
                        description: f
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        type_text,
                        args_text,
                        args,
                        has_default: f
                            .get("defaultValue")
                            .is_some_and(|value| !value.is_null()),
                    });
                }
            } else if let Some(arr) = t.get("enumValues").and_then(Value::as_array) {
                for f in arr {
                    let fname = f
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if fname.is_empty() {
                        continue;
                    }
                    fields.push(GraphqlSchemaField {
                        name: fname,
                        description: f
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        type_text: "enum".into(),
                        args_text: String::new(),
                        args: Vec::new(),
                        has_default: false,
                    });
                }
            }
            let interfaces: Vec<String> = t
                .get("interfaces")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("name").and_then(Value::as_str))
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let possible_types: Vec<String> = t
                .get("possibleTypes")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.get("name").and_then(Value::as_str))
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let is_one_of = t
                .get("isOneOf")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            types.push(GraphqlSchemaType {
                name,
                kind,
                description,
                fields,
                interfaces,
                possible_types,
                is_one_of,
            });
        }
    }
    types.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    let mut directives = Vec::new();
    if let Some(arr) = schema.get("directives").and_then(Value::as_array) {
        for directive in arr {
            let name = directive
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if name.is_empty() {
                continue;
            }
            let args = directive
                .get("args")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|arg| {
                            let arg_name =
                                arg.get("name").and_then(Value::as_str)?.trim().to_string();
                            if arg_name.is_empty() {
                                return None;
                            }
                            let type_text = arg
                                .get("type")
                                .map(format_type_ref)
                                .unwrap_or_else(|| "?".into());
                            let has_default = arg
                                .get("defaultValue")
                                .is_some_and(|value| !value.is_null());
                            Some(GraphqlDirectiveArg {
                                name: arg_name,
                                type_text,
                                has_default,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let locations = directive
                .get("locations")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            directives.push(GraphqlDirectiveDef {
                name,
                args,
                repeatable: directive
                    .get("isRepeatable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                locations,
            });
        }
    }
    Ok(GraphqlSchema {
        query_type: name_of("queryType"),
        mutation_type: name_of("mutationType"),
        subscription_type: name_of("subscriptionType"),
        types,
        directives,
    })
}

/// Human readable signature of one schema field.
pub fn graphql_field_signature(field: &GraphqlSchemaField) -> String {
    if field.args_text.is_empty() {
        format!("{}: {}", field.name, field.type_text)
    } else {
        format!("{}({}): {}", field.name, field.args_text, field.type_text)
    }
}

fn base_type_name(type_text: &str) -> String {
    type_text
        .trim()
        .trim_end_matches('!')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('!')
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string()
}

fn schema_type<'a>(schema: &'a GraphqlSchema, name: &str) -> Option<&'a GraphqlSchemaType> {
    schema.types.iter().find(|t| t.name == name)
}

fn schema_field<'a>(
    schema: &'a GraphqlSchema,
    type_name: &str,
    field_name: &str,
) -> Option<&'a GraphqlSchemaField> {
    schema_type(schema, type_name)?
        .fields
        .iter()
        .find(|f| f.name == field_name)
}

fn hint_for(type_name: &str, field: &GraphqlSchemaField) -> GraphqlFieldHint {
    GraphqlFieldHint {
        type_name: type_name.to_string(),
        field_name: field.name.clone(),
        signature: graphql_field_signature(field),
        description: field.description.clone(),
        has_args: !field.args_text.is_empty(),
    }
}

/// All schema fields (types + fields) matching a case-insensitive filter, used
/// by the schema browser panel.
pub fn graphql_all_field_hints(schema: &GraphqlSchema, filter: &str) -> Vec<GraphqlFieldHint> {
    let needle = filter.trim().to_lowercase();
    let mut out = Vec::new();
    for t in &schema.types {
        for f in &t.fields {
            let signature = graphql_field_signature(f);
            if needle.is_empty()
                || t.name.to_lowercase().contains(&needle)
                || f.name.to_lowercase().contains(&needle)
                || signature.to_lowercase().contains(&needle)
            {
                out.push(GraphqlFieldHint {
                    type_name: t.name.clone(),
                    field_name: f.name.clone(),
                    signature,
                    description: f.description.clone(),
                    has_args: !f.args_text.is_empty(),
                });
                if out.len() >= 200 {
                    return out;
                }
            }
        }
    }
    out
}

/// Context-aware field suggestions for the cursor position inside `query`.
/// Resolves the enclosing selection set type (root query / mutation /
/// subscription or the return type of the parent field) and filters fields by
/// the identifier prefix before the cursor.
pub fn graphql_field_hints(
    schema: &GraphqlSchema,
    query: &str,
    cursor: usize,
) -> Vec<GraphqlFieldHint> {
    let mut cursor = cursor.min(query.len());
    while cursor > 0 && !query.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let prefix = &query[..cursor];
    let Ok(tokens) = tokenize(prefix) else {
        return Vec::new();
    };
    let root_query = schema
        .query_type
        .clone()
        .unwrap_or_else(|| "Query".into());
    let root_mutation = schema
        .mutation_type
        .clone()
        .unwrap_or_else(|| "Mutation".into());
    let root_subscription = schema
        .subscription_type
        .clone()
        .unwrap_or_else(|| "Subscription".into());
    let mut root = root_query;
    let mut frames: Vec<Option<String>> = Vec::new();
    let mut last_field_type: Option<String> = None;
    let mut pending_brace_type: Option<String> = None;
    let mut prev_was_on = false;
    let mut i = 0usize;
    let n = tokens.len();
    // Determine root operation type from the first top-level keyword.
    while i < n {
        match &tokens[i].tok {
            Tok::Name(name) if frames.is_empty() => {
                if name == "mutation" {
                    root = root_mutation.clone();
                    break;
                }
                if name == "subscription" {
                    root = root_subscription.clone();
                    break;
                }
                if name == "query" {
                    break;
                }
                if name == "fragment" {
                    break;
                }
            }
            _ => {}
        }
        break;
    }
    i = 0;
    let mut skip_next_name = false;
    while i < n {
        match tokens[i].tok.clone() {
            Tok::Spread => {
                skip_next_name = false;
                // Inline fragment `... on Type {` — the next name after `on` is a type.
                if i + 2 < n
                    && matches!(&tokens[i + 1].tok, Tok::Name(x) if x == "on")
                {
                    if let Tok::Name(type_name) = &tokens[i + 2].tok {
                        pending_brace_type = Some(type_name.clone());
                    }
                }
            }
            Tok::Punct('(') => {
                // Skip argument list (nested parens allowed).
                let mut depth = 0usize;
                while i < n {
                    match tokens[i].tok {
                        Tok::Punct('(') => depth += 1,
                        Tok::Punct(')') => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                continue;
            }
            Tok::Punct('@') => {
                skip_next_name = true;
            }
            Tok::Punct('{') => {
                let next_type = if frames.is_empty() {
                    Some(root.clone())
                } else {
                    pending_brace_type
                        .take()
                        .or_else(|| last_field_type.take())
                };
                frames.push(next_type);
                last_field_type = None;
                pending_brace_type = None;
            }
            Tok::Punct('}') => {
                frames.pop();
                last_field_type = None;
                pending_brace_type = None;
            }
            Tok::Name(name) => {
                if skip_next_name {
                    skip_next_name = false;
                } else if prev_was_on {
                    pending_brace_type = Some(name);
                } else {
                    // Alias: `name: field`
                    let is_alias = matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Punct(':')));
                    if !is_alias {
                        if let Some(Some(frame_type)) = frames.last() {
                            if let Some(field) = schema_field(schema, frame_type, &name) {
                                last_field_type =
                                    Some(base_type_name(&field.type_text));
                            } else {
                                last_field_type = None;
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        prev_was_on = matches!(&tokens[i].tok, Tok::Name(x) if x == "on");
        i += 1;
    }
    let current_type = frames
        .last()
        .cloned()
        .flatten()
        .or_else(|| if frames.is_empty() { Some(root) } else { None });
    let Some(current_type) = current_type else {
        return Vec::new();
    };
    let Some(type_info) = schema_type(schema, &current_type) else {
        return Vec::new();
    };
    // Prefix word before cursor.
    let mut word_start = prefix.len();
    for (idx, ch) in prefix.char_indices().rev() {
        if ch == '_' || ch.is_ascii_alphanumeric() {
            word_start = idx;
        } else {
            break;
        }
    }
    let word = &prefix[word_start..];
    let lower = word.to_lowercase();
    let mut out: Vec<GraphqlFieldHint> = type_info
        .fields
        .iter()
        .filter(|f| f.name.to_lowercase().contains(&lower))
        .map(|f| hint_for(&type_info.name, f))
        .collect();
    // Prefix matches first.
    out.sort_by_key(|h| {
        let starts = !h.field_name.to_lowercase().starts_with(&lower);
        (starts, h.field_name.to_lowercase())
    });
    out.truncate(80);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphql_query_validation_accepts_documents_and_reports_positions() {
        let valid = r#"
            # comment
            query GetUser($id: ID!, $withPosts: Boolean = false) {
              user(id: $id) {
                id
                name
                posts @include(if: $withPosts) { title }
                ... on Admin { permissions }
              }
              ...UserFields
            }
            fragment UserFields on User { email }
        "#;
        assert!(validate_graphql_query(valid).is_ok());
        assert!(validate_graphql_query("{ viewer { login } }").is_ok());
        assert!(validate_graphql_query(
            "mutation Create($input: UserInput!) { createUser(input: $input) { id } }"
        )
        .is_ok());
        assert!(validate_graphql_query("subscription { messageAdded { text } }").is_ok());
        assert!(validate_graphql_query(r#"{ search(q: "a \"b\"", tags: ["x", "y"], n: 1.5) { id } }"#).is_ok());
        assert!(validate_graphql_query("{ a(s: \"\"\"block\"\"\") { b } }").is_ok());

        let missing_brace = validate_graphql_query("query {\n  user {\n    id\n}").unwrap_err();
        assert_eq!(missing_brace.line, 4);
        assert!(missing_brace.to_string().contains("GraphQL 语法错误"));
        assert!(validate_graphql_query("query { field( }").is_err());
        assert!(validate_graphql_query("query { field: }").is_err());
        assert!(validate_graphql_query("notGraphql").is_err());
        assert!(validate_graphql_query("").is_err());
        assert!(validate_graphql_query("{ }").is_err());
        assert!(validate_graphql_query("{ a(s: \"unterminated) { b } }").is_err());
    }

    #[test]
    fn graphql_payload_validates_query_and_variables() {
        let payload = graphql_payload("{ viewer { login } }", r#"{"id":"1"}"#).unwrap();
        let value: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["query"], "{ viewer { login } }");
        assert_eq!(value["variables"]["id"], "1");

        let no_vars = graphql_payload("{ viewer { login } }", "   ").unwrap();
        let value: Value = serde_json::from_str(&no_vars).unwrap();
        assert!(value.get("variables").is_none());

        assert!(graphql_payload("query {", "{}").is_err());
        assert!(graphql_payload("{ a }", "[1,2]")
            .unwrap_err()
            .contains("必须是 JSON 对象"));
        let err = graphql_payload("{ a }", "{ bad }").unwrap_err();
        assert!(err.contains("Variables JSON 语法错误"));
        assert!(validate_graphql_variables("").is_ok());
        assert!(validate_graphql_variables(r#"{"a": 1}"#).is_ok());
        assert!(validate_graphql_variables("123").is_err());
    }

    #[test]
    fn graphql_introspection_parses_schema_and_builds_field_hints() {
        let schema_json = serde_json::json!({
            "data": {
                "__schema": {
                    "queryType": { "name": "Query" },
                    "mutationType": { "name": "Mutation" },
                    "subscriptionType": null,
                    "types": [
                        {
                            "kind": "OBJECT",
                            "name": "Query",
                            "description": "Root query",
                            "fields": [
                                {
                                    "name": "user",
                                    "description": "Fetch one user",
                                    "args": [
                                        { "name": "id", "type": { "kind": "NON_NULL", "name": null, "ofType": { "kind": "SCALAR", "name": "ID" } } }
                                    ],
                                    "type": { "kind": "OBJECT", "name": "User" }
                                },
                                { "name": "viewer", "args": [], "type": { "kind": "OBJECT", "name": "User" } }
                            ]
                        },
                        {
                            "kind": "OBJECT",
                            "name": "User",
                            "fields": [
                                { "name": "id", "args": [], "type": { "kind": "NON_NULL", "name": null, "ofType": { "kind": "SCALAR", "name": "ID" } } },
                                { "name": "name", "args": [], "type": { "kind": "SCALAR", "name": "String" } },
                                { "name": "posts", "args": [], "type": { "kind": "LIST", "ofType": { "kind": "OBJECT", "name": "Post" } } }
                            ]
                        },
                        { "kind": "OBJECT", "name": "Post", "fields": [ { "name": "title", "args": [], "type": { "kind": "SCALAR", "name": "String" } } ] },
                        {
                            "kind": "OBJECT",
                            "name": "Mutation",
                            "fields": [
                                { "name": "createUser", "args": [{ "name": "name", "type": { "kind": "SCALAR", "name": "String" } }], "type": { "kind": "OBJECT", "name": "User" } }
                            ]
                        },
                        { "kind": "SCALAR", "name": "String", "fields": null },
                        {
                            "kind": "ENUM",
                            "name": "Role",
                            "enumValues": [ { "name": "ADMIN" }, { "name": "MEMBER" } ]
                        },
                        { "kind": "OBJECT", "name": "__Schema", "fields": [] }
                    ]
                }
            }
        });
        let schema = parse_graphql_introspection(&schema_json).unwrap();
        assert_eq!(schema.query_type.as_deref(), Some("Query"));
        assert_eq!(schema.mutation_type.as_deref(), Some("Mutation"));
        assert!(schema.subscription_type.is_none());
        assert!(schema.types.iter().all(|t| t.name != "__Schema"));
        let query_type = schema.types.iter().find(|t| t.name == "Query").unwrap();
        let user_field = query_type.fields.iter().find(|f| f.name == "user").unwrap();
        assert_eq!(user_field.type_text, "User");
        assert_eq!(graphql_field_signature(user_field), "user(id: ID!): User");
        let user = schema.types.iter().find(|t| t.name == "User").unwrap();
        let id_field = user.fields.iter().find(|f| f.name == "id").unwrap();
        assert_eq!(id_field.type_text, "ID!");
        let posts = user.fields.iter().find(|f| f.name == "posts").unwrap();
        assert_eq!(posts.type_text, "[Post]");

        // Root hints with prefix.
        let root_hints = graphql_field_hints(&schema, "{ us", 4);
        assert_eq!(root_hints.len(), 1);
        assert_eq!(root_hints[0].field_name, "user");
        assert!(root_hints[0].has_args);
        assert_eq!(root_hints[0].signature, "user(id: ID!): User");

        // Nested selection set resolves the field return type.
        let nested_query = "query { user(id: \"1\") { na";
        let nested = graphql_field_hints(&schema, nested_query, nested_query.len());
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].field_name, "name");
        assert_eq!(nested[0].type_name, "User");

        // List field return type and deeper nesting.
        let deep_query = "{ user { posts { ti";
        let deep = graphql_field_hints(&schema, deep_query, deep_query.len());
        assert_eq!(deep.len(), 1);
        assert_eq!(deep[0].field_name, "title");

        // Inline fragment type switches context.
        let frag_query = "{ user { ... on Post { ti";
        let frag = graphql_field_hints(&schema, frag_query, frag_query.len());
        assert_eq!(frag.len(), 1);
        assert_eq!(frag[0].field_name, "title");

        // Mutation root.
        let mutation_query = "mutation { create";
        let mutation = graphql_field_hints(&schema, mutation_query, mutation_query.len());
        assert_eq!(mutation.len(), 1);
        assert_eq!(mutation[0].field_name, "createUser");

        // Schema filter lists matching fields across types.
        let filtered = graphql_all_field_hints(&schema, "post");
        assert!(filtered.iter().any(|h| h.field_name == "posts"));
        assert!(filtered.iter().any(|h| h.field_name == "title"));
        let enum_hints = graphql_all_field_hints(&schema, "ADMIN");
        assert!(enum_hints.iter().any(|h| h.type_name == "Role"));

        // Errors surface readable messages.
        let error = parse_graphql_introspection(&serde_json::json!({
            "errors": [{ "message": "Unauthorized" }]
        }))
        .unwrap_err();
        assert!(error.contains("Unauthorized"));
        assert!(parse_graphql_introspection(&serde_json::json!({"data": {}})).is_err());
    }

    #[test]
    fn graphql_query_validates_builtin_and_schema_directives() {
        // Built-in directive validation without a loaded schema.
        assert!(validate_graphql_query(
            "query Q($cond: Boolean!) { a @include(if: $cond) { b } ... on T @skip(if: $cond) { c } ...F @skip(if: true) } fragment F on T { d }"
        )
        .is_ok());
        // Unknown custom directives are tolerated until a schema is loaded.
        assert!(validate_graphql_query("{ a @custom(flag: 1) }").is_ok());

        let err = validate_graphql_query("query @deprecated { a }").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Directive);
        assert!(err.to_string().contains("GraphQL 指令错误"), "{err}");
        assert!(err.to_string().contains("不能用于 `QUERY`"), "{err}");

        let err = validate_graphql_query("{ a @skip(if: 1) }").unwrap_err();
        assert!(err.to_string().contains("类型不匹配（期望 Boolean!）"), "{err}");
        let err = validate_graphql_query("{ a @skip }").unwrap_err();
        assert!(err.to_string().contains("缺少必填参数 `if`"), "{err}");
        let err = validate_graphql_query("{ a @skip(if: true) @skip(if: false) }").unwrap_err();
        assert!(err.to_string().contains("未声明 repeatable"), "{err}");
        let err = validate_graphql_query("{ a @skip(if: true, extra: 1) }").unwrap_err();
        assert!(err.to_string().contains("不支持参数 `extra`"), "{err}");
        let syntax = validate_graphql_query("{").unwrap_err();
        assert_eq!(syntax.kind, GraphqlErrorKind::Syntax);

        let sdl = r#"
            directive @auth(role: String = "user", tags: [String!], filter: FilterInput) repeatable on FIELD | QUERY | FRAGMENT_SPREAD | INLINE_FRAGMENT
            directive @flag(on: Boolean!) on FIELD
            directive @once on FIELD
            input FilterInput { active: Boolean!, mode: Mode }
            enum Mode { FAST SLOW }
            type Query { ok: Boolean }
        "#;
        let schema = crate::parse_graphql_sdl(sdl).expect("SDL schema");
        assert_eq!(schema.directives.len(), 3);
        assert!(schema
            .directives
            .iter()
            .any(|d| d.name == "auth" && d.repeatable && d.args.len() == 3));

        let valid = r#"
            query Q($role: String!, $cond: Boolean!)
              @auth(role: $role, filter: {active: true, mode: FAST}) {
              ok
                @auth(role: "admin")
                @auth(tags: ["a", "b"])
                @flag(on: $cond)
                @once
                @include(if: $cond)
              ...Frag @skip(if: $cond)
            }
            fragment Frag on Query { ok }
        "#;
        assert!(validate_graphql_query_with_schema(valid, &schema).is_ok());

        let cases: &[(&str, &str)] = &[
            ("{ ok @nope }", "未知指令 `@nope`"),
            ("query @once { ok }", "不能用于 `QUERY`"),
            ("{ ok @once @once }", "未声明 repeatable"),
            ("{ ok @auth(bad: 1) }", "不支持参数 `bad`"),
            ("{ ok @auth(role: \"a\", role: \"b\") }", "参数 `role` 重复"),
            ("{ ok @flag }", "缺少必填参数 `on`"),
            (
                "{ ok @flag(on: \"yes\") }",
                "类型不匹配（期望 Boolean!）：期望布尔字面量",
            ),
            ("{ ok @flag(on: null) }", "类型 `Boolean!` 非空，不能为 null"),
            (
                "{ ok @auth(filter: {active: true, mode: BAD}) }",
                "枚举 `Mode` 不包含值 `BAD`",
            ),
            (
                "{ ok @auth(filter: {active: true, nope: 1}) }",
                "输入对象 `FilterInput` 不存在字段 `nope`",
            ),
            (
                "{ ok @auth(filter: {active: true, active: false}) }",
                "输入对象 `FilterInput` 字段 `active` 重复",
            ),
            (
                "{ ok @auth(tags: [\"a\", 2]) }",
                "第 2 项：期望字符串字面量",
            ),
        ];
        for (query, expected) in cases {
            let err = validate_graphql_query_with_schema(query, &schema).unwrap_err();
            assert_eq!(err.kind, GraphqlErrorKind::Directive, "{query}");
            assert!(err.to_string().contains(expected), "{query} => {err}");
        }
        // A single value coerces to a list type per GraphQL input coercion.
        assert!(validate_graphql_query_with_schema("{ ok @auth(tags: \"single\") }", &schema)
            .is_ok());
    }

    #[test]
    fn graphql_introspection_retains_directive_definitions() {
        let schema_json = serde_json::json!({
            "data": {
                "__schema": {
                    "queryType": { "name": "Query" },
                    "types": [
                        {
                            "kind": "OBJECT",
                            "name": "Query",
                            "fields": [
                                { "name": "ok", "args": [], "type": { "kind": "SCALAR", "name": "Boolean" } }
                            ]
                        }
                    ],
                    "directives": [
                        {
                            "name": "auth",
                            "isRepeatable": false,
                            "locations": ["FIELD"],
                            "args": [
                                {
                                    "name": "role",
                                    "type": { "kind": "SCALAR", "name": "String" },
                                    "defaultValue": "\"user\""
                                },
                                {
                                    "name": "force",
                                    "type": { "kind": "NON_NULL", "ofType": { "kind": "SCALAR", "name": "Boolean" } }
                                }
                            ]
                        }
                    ]
                }
            }
        });
        let schema = parse_graphql_introspection(&schema_json).unwrap();
        assert_eq!(schema.directives.len(), 1);
        let directive = &schema.directives[0];
        assert_eq!(directive.name, "auth");
        assert_eq!(directive.locations, vec!["FIELD"]);
        assert_eq!(directive.args.len(), 2);
        assert!(directive.args[0].has_default);
        assert!(!directive.args[1].has_default);
        assert_eq!(directive.args[1].type_text, "Boolean!");

        assert!(validate_graphql_query_with_schema(
            "{ ok @auth(force: true, role: \"admin\") }",
            &schema
        )
        .is_ok());
        let err = validate_graphql_query_with_schema("{ ok @auth(role: \"admin\") }", &schema)
            .unwrap_err();
        assert!(err.to_string().contains("缺少必填参数 `force`"), "{err}");
        let err = validate_graphql_query_with_schema("{ ok @auth(force: 1) }", &schema).unwrap_err();
        assert!(err.to_string().contains("类型不匹配（期望 Boolean!）"), "{err}");
    }

    #[test]
    fn graphql_variables_validate_against_schema_types() {
        let schema = crate::parse_graphql_sdl(
            r#"
            scalar DateTime
            enum Role { ADMIN USER }
            input FilterInput {
              active: Boolean!
              limit: Int = 10
              tags: [String!]
              role: Role
            }
            type Query {
              ok: Boolean
              withId(id: ID!, count: Int, filter: FilterInput, roles: [Role!], when: DateTime): Boolean
            }
            "#,
        )
        .expect("schema");

        let query = "query Q($id: ID!, $count: Int = 3, $filter: FilterInput, $roles: [Role!], $when: DateTime) { withId(id: $id, count: $count, filter: $filter, roles: $roles, when: $when) }";
        assert!(validate_graphql_query_with_schema(query, &schema).is_ok());
        assert!(validate_graphql_variables_with_schema(
            query,
            r#"{"id":123,"filter":{"active":true,"tags":["a"],"role":"ADMIN"},"roles":"USER","when":"2026-01-01T00:00:00Z"}"#,
            &schema
        )
        .is_ok());
        assert!(validate_graphql_variables_with_schema(query, r#"{"id":"u-1"}"#, &schema).is_ok());
        assert!(validate_graphql_variables_with_schema(
            query,
            r#"{"id":"u-1","count":null}"#,
            &schema
        )
        .is_ok());

        let def_cases = [
            ("query Q($id: ID!, $id: Int) { ok }", "重复定义"),
            ("query Q($x: Missing) { ok }", "Schema 中不存在类型 `Missing`"),
            ("query Q($x: Query) { ok }", "不能作为变量类型"),
            ("query Q($x: Boolean = \"yes\") { ok }", "默认值类型不匹配"),
            ("query Q($x: Int = $y) { ok }", "默认值不能引用变量"),
            ("query Q($xs: [Int!] = [1, \"a\"]) { ok }", "第 2 项"),
        ];
        for (source, expected) in def_cases {
            let err = validate_graphql_query_with_schema(source, &schema).unwrap_err();
            assert_eq!(err.kind, GraphqlErrorKind::Variable, "{source}");
            assert!(
                err.to_string().contains("GraphQL 变量错误"),
                "{source}: {err}"
            );
            assert!(err.to_string().contains(expected), "{source}: {err}");
        }

        let var_cases: &[(&str, &str, &str)] = &[
            ("query Q($id: ID!) { ok }", "", "缺少必填变量 `$id`"),
            (
                "query Q($id: ID!) { ok }",
                r#"{"id":null}"#,
                "非空，不能为 null",
            ),
            (
                "query Q($id: ID!) { ok }",
                r#"{"id":{"a":1}}"#,
                "期望字符串或整数 ID",
            ),
            ("query Q($n: Int!) { ok }", r#"{"n":1.5}"#, "期望整数"),
            (
                "query Q($n: Int!) { ok }",
                r#"{"n":2147483648}"#,
                "超出 32 位整数范围",
            ),
            (
                "query Q($ok: Boolean!) { ok }",
                r#"{"ok":"yes"}"#,
                "期望布尔值",
            ),
            (
                "query Q($role: Role!) { ok }",
                r#"{"role":"ROOT"}"#,
                "枚举 `Role` 不包含值 `ROOT`",
            ),
            (
                "query Q($filter: FilterInput!) { ok }",
                r#"{"filter":{}}"#,
                "缺少必填字段 `active`",
            ),
            (
                "query Q($filter: FilterInput!) { ok }",
                r#"{"filter":{"active":true,"nope":1}}"#,
                "不存在字段 `nope`",
            ),
            (
                "query Q($filter: FilterInput!) { ok }",
                r#"{"filter":{"active":"yes"}}"#,
                "字段 `active`：期望布尔值",
            ),
            (
                "query Q($roles: [Role!]) { ok }",
                r#"{"roles":["ADMIN",1]}"#,
                "第 2 项：期望枚举 `Role`",
            ),
            (
                "query Q($roles: [Role!]) { ok }",
                r#"{"roles":["ADMIN",null]}"#,
                "第 2 项：类型 `Role!` 非空",
            ),
        ];
        for (source, vars, expected) in var_cases {
            let err = validate_graphql_variables_with_schema(source, vars, &schema).unwrap_err();
            assert!(err.contains(expected), "{source} / {vars} => {err}");
        }
        assert!(validate_graphql_variables_with_schema(
            "query Q($limit: Int = 10) { ok }",
            "",
            &schema
        )
        .is_ok());
        assert!(validate_graphql_variables_with_schema(
            "query {",
            r#"{"id":"x"}"#,
            &schema
        )
        .is_ok());

        let intro = parse_graphql_introspection(&serde_json::json!({
            "data": {
                "__schema": {
                    "queryType": { "name": "Query" },
                    "types": [
                        {
                            "kind": "INPUT_OBJECT",
                            "name": "Filter",
                            "inputFields": [
                                { "name": "active", "type": { "kind": "NON_NULL", "ofType": { "kind": "SCALAR", "name": "Boolean" } } },
                                { "name": "limit", "type": { "kind": "SCALAR", "name": "Int" }, "defaultValue": "10" }
                            ]
                        },
                        {
                            "kind": "OBJECT",
                            "name": "Query",
                            "fields": [
                                { "name": "ok", "args": [], "type": { "kind": "SCALAR", "name": "Boolean" } }
                            ]
                        }
                    ]
                }
            }
        }))
        .unwrap();
        let filter = intro.types.iter().find(|t| t.name == "Filter").unwrap();
        assert!(!filter.fields[0].has_default);
        assert!(filter.fields[1].has_default);
    }

    #[test]
    fn graphql_unused_variables_are_rejected_across_operations_and_fragments() {
        let err =
            validate_graphql_query("query Q($id: ID!) {\n  user { id }\n}").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Variable);
        assert_eq!(err.line, 1);
        assert!(err.message.contains("变量 `$id` 未被使用"), "{err}");
        assert!(err.to_string().starts_with("GraphQL 变量错误："), "{err}");

        assert!(validate_graphql_query(
            "query Q($id: ID!, $cond: Boolean!, $limit: Int) {\n  user(id: $id) @include(if: $cond) { posts(limit: $limit) { id } }\n}"
        )
        .is_ok());
        assert!(validate_graphql_query(
            "query Q($id: ID!, $cond: Boolean!) { ...F @skip(if: $cond) } fragment F on Query { user(id: $id) { id } }"
        )
        .is_ok());
        assert!(validate_graphql_query(
            "query Q($x: ID!, $y: Boolean!) { search(ids: [$x], filter: {flag: $y}) { id } ... on Query { ok } }"
        )
        .is_ok());
        // A variable used only by an operation's directive counts as used.
        assert!(validate_graphql_query(
            "query Q($cond: Boolean!) @custom(flag: $cond) { ok }"
        )
        .is_ok());
        // Variables used in fragments are scoped to each operation separately.
        let err = validate_graphql_query(
            "query A($id: ID!) { ...F } query B($id: ID!) { ok } fragment F on Query { user(id: $id) { id } }",
        )
        .unwrap_err();
        assert!(err.message.contains("变量 `$id` 未被使用"), "{err}");
        assert_eq!(err.line, 1);

        let schema = crate::parse_graphql_sdl("type Query { ok: Boolean }").expect("schema");
        let err = validate_graphql_query_with_schema("query Q($id: ID!) { ok }", &schema)
            .unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Variable);
        assert!(err.message.contains("变量 `$id` 未被使用"), "{err}");
    }

    #[test]
    fn graphql_variable_uses_are_defined_and_plain_definitions_checked() {
        let err = validate_graphql_query("query Q { field(a: $missing) }").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Variable);
        assert_eq!(err.line, 1);
        assert!(err.message.contains("未定义变量 `$missing`"), "{err}");
        assert!(err.to_string().starts_with("GraphQL 变量错误："), "{err}");

        let err = validate_graphql_query("{ a @custom(x: $missing) }").unwrap_err();
        assert!(err.message.contains("未定义变量 `$missing`"), "{err}");
        assert!(validate_graphql_query(
            "query Q($x: Int) { field(a: $x) @custom(x: [{k: $x}]) }"
        )
        .is_ok());
        assert!(validate_graphql_query(
            "query Q($id: ID!) { ...F } fragment F on Query { user(id: $id) { id } }"
        )
        .is_ok());

        let err = validate_graphql_query(
            "{ ...F } fragment F on Query { user(id: $id) { id } }",
        )
        .unwrap_err();
        assert!(err.message.contains("未定义变量 `$id`"), "{err}");

        let err = validate_graphql_query("query Q($a: Int, $a: Int) { x(a: $a) }").unwrap_err();
        assert!(err.message.contains("变量 `$a` 重复定义"), "{err}");
        let err = validate_graphql_query(
            "query Q($a: Int = $b, $b: Int) { x(a: $a, b: $b) }",
        )
        .unwrap_err();
        assert!(err.message.contains("默认值不能引用变量"), "{err}");

        assert!(validate_graphql_query(
            "query A($id: ID!) { ...F } query B($id: ID!) { ...F } fragment F on Query { user(id: $id) { id } }"
        )
        .is_ok());
        let err = validate_graphql_query(
            "query A($id: ID!) { ...F } query B { ...F } fragment F on Query { user(id: $id) { id } }",
        )
        .unwrap_err();
        assert!(err.message.contains("未定义变量 `$id`"), "{err}");
    }

    #[test]
    fn graphql_operation_names_subscription_roots_and_duplicate_inputs_are_validated() {
        let err = validate_graphql_query("query Q { ok }\nquery Q { ok }").unwrap_err();
        assert!(err.message.contains("操作名称「Q」重复定义"), "{err}");
        assert_eq!(err.line, 2);

        let err = validate_graphql_query("{ ok }\n{ ok }").unwrap_err();
        assert!(err.message.contains("匿名操作必须单独存在"), "{err}");
        let err = validate_graphql_query("query A { ok }\n{ ok }").unwrap_err();
        assert!(err.message.contains("匿名操作必须单独存在"), "{err}");

        assert!(validate_graphql_query("subscription S { only }").is_ok());
        assert!(validate_graphql_query("subscription S { only only }").is_ok());
        assert!(validate_graphql_query(
            "subscription S { ...F }\nfragment F on Subscription { only }"
        )
        .is_ok());
        let err = validate_graphql_query("subscription S { a b }").unwrap_err();
        assert!(
            err.message.contains("订阅操作只能包含一个根字段（实际 2 个）"),
            "{err}"
        );
        let err = validate_graphql_query("subscription S { x: a y: a }").unwrap_err();
        assert!(err.message.contains("订阅操作只能包含一个根字段"), "{err}");
        let err = validate_graphql_query("subscription S { __typename }").unwrap_err();
        assert!(err.message.contains("不能是内省字段"), "{err}");

        let schema = crate::parse_graphql_sdl(
            "type Query { ok: Boolean }\ntype Subscription { only: String }",
        )
        .expect("schema");
        assert!(validate_graphql_query_with_schema("subscription S { only }", &schema).is_ok());
        let err = validate_graphql_query_with_schema("subscription S { only a: only }", &schema)
            .unwrap_err();
        assert!(err.message.contains("订阅操作只能包含一个根字段"), "{err}");

        let err = validate_graphql_query("fragment on on Query { ok }\n{ ok }").unwrap_err();
        assert!(err.message.contains("Fragment 名称不能为保留字"), "{err}");

        let err = validate_graphql_query(
            "query Q($a: [Int] = [$b], $b: Int) { x(a: $a, b: $b) }",
        )
        .unwrap_err();
        assert!(err.message.contains("默认值不能引用变量"), "{err}");

        let err = validate_graphql_query(
            "query Q($a: Int, $b: Int) { field(x: $a, x: $b) }",
        )
        .unwrap_err();
        assert!(err.message.contains("字段 `field` 参数 `x` 重复"), "{err}");
        let err = validate_graphql_query(
            "query Q($v: Int) { field @custom(a: 1, a: $v) }",
        )
        .unwrap_err();
        assert!(err.message.contains("指令 `@custom` 参数 `a` 重复"), "{err}");
        let err = validate_graphql_query(
            "query Q($v: Int) { field(a: { x: 1, x: $v }) }",
        )
        .unwrap_err();
        assert!(err.message.contains("输入对象字段 `x` 重复"), "{err}");
        let err = validate_graphql_query(
            "query Q($a: [Int] = [{x: 1, x: 2}], $b: Int) { field(a: $a, b: $b) }",
        )
        .unwrap_err();
        assert!(err.message.contains("输入对象字段 `x` 重复"), "{err}");
        assert!(validate_graphql_query(
            "query Q($v: Int) { field(a: { x: $v }) }\nquery R { ok }"
        )
        .is_ok());

        let err = validate_graphql_query("{ ...Missing }").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Field);
        assert!(err.message.contains("未知 Fragment `...Missing`"), "{err}");
        let err = validate_graphql_query("subscription S { ...Missing }").unwrap_err();
        assert!(err.message.contains("未知 Fragment `...Missing`"), "{err}");
        assert!(validate_graphql_query_with_schema("{ ...Missing }", &schema)
            .unwrap_err()
            .message
            .contains("未知 Fragment `...Missing`"));
        let err = validate_graphql_query(
            "query Q($a: Int @custom(x: $b), $b: Int) { field(a: $a, b: $b) }",
        )
        .unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Variable);
        assert!(
            err.message.contains("变量定义上的指令参数不能引用变量"),
            "{err}"
        );
        assert!(validate_graphql_query(
            "query Q($a: Int @custom(x: 1)) { field(a: $a) }"
        )
        .is_ok());

        let intro_schema = crate::parse_graphql_sdl(
            "type Query { ok: Boolean user: User }\ntype Mutation { ping: Boolean }\ntype User { id: ID }",
        )
        .expect("schema");
        assert!(validate_graphql_query_with_schema(
            crate::GRAPHQL_INTROSPECTION_QUERY,
            &intro_schema
        )
        .is_ok());
        let err = validate_graphql_query_with_schema(
            "query { __schema { types } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(err.message.contains("需要选择子字段"), "{err}");
        let err = validate_graphql_query_with_schema(
            "query { __type(name: \"Query\") { name nope } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(err.message.contains("不存在字段 `nope`"), "{err}");
        let err = validate_graphql_query_with_schema(
            "query { __type(name: \"Query\") { __schema } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(err.message.contains("不存在字段 `__schema`"), "{err}");
        let err = validate_graphql_query_with_schema("query { __type { name } }", &intro_schema)
            .unwrap_err();
        assert!(err.message.contains("缺少必填参数 `name`"), "{err}");
        let err = validate_graphql_query_with_schema(
            "query { __type(name: 123) { name } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(err.message.contains("参数 `name` 类型不匹配"), "{err}");
        assert!(validate_graphql_query_with_schema("query { __typename }", &intro_schema).is_ok());
        let err = validate_graphql_query_with_schema(
            "mutation { __schema { types { name } } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(
            err.message.contains("类型 `Mutation` 不存在字段 `__schema`"),
            "{err}"
        );
        let err = validate_graphql_query_with_schema(
            "query { user { __schema { types { name } } } }",
            &intro_schema,
        )
        .unwrap_err();
        assert!(
            err.message.contains("类型 `User` 不存在字段 `__schema`"),
            "{err}"
        );
        assert!(validate_graphql_query_with_schema(
            "query { __type(name: \"User\") { kind name fields(includeDeprecated: false) { name } } }",
            &intro_schema
        )
        .is_ok());
        assert!(validate_graphql_query_with_schema(
            "query { __schema { queryType { name } types { ...F } } }\nfragment F on __Type { kind name }",
            &intro_schema
        )
        .is_ok());

        let one_of_schema = crate::parse_graphql_sdl(
            "type Query { search(by: SearchBy): String }\ninput SearchBy @oneOf { id: ID email: String }",
        )
        .expect("oneOf schema");
        assert!(
            one_of_schema
                .types
                .iter()
                .find(|ty| ty.name == "SearchBy")
                .unwrap()
                .is_one_of
        );
        assert!(validate_graphql_query_with_schema(
            "query Q($by: SearchBy) { search(by: $by) }",
            &one_of_schema
        )
        .is_ok());
        assert!(validate_graphql_query_with_schema(
            "{ search(by: { id: \"1\" }) }",
            &one_of_schema
        )
        .is_ok());
        for (query, needle) in [
            ("{ search(by: {}) }", "必须且只能提供一个字段"),
            (
                "{ search(by: { id: \"1\", email: \"a@b\" }) }",
                "必须且只能提供一个字段（实际 2 个）",
            ),
            ("{ search(by: { id: null }) }", "不能为 null"),
        ] {
            let err = validate_graphql_query_with_schema(query, &one_of_schema).unwrap_err();
            assert!(err.message.contains(needle), "{query}: {err}");
        }
        assert!(validate_graphql_variables_with_schema(
            "query Q($by: SearchBy) { search(by: $by) }",
            r#"{"by":{"email":"a@b.c"}}"#,
            &one_of_schema
        )
        .is_ok());
        for (vars, needle) in [
            (r#"{"by":{}}"#, "必须且只能提供一个字段"),
            (
                r#"{"by":{"id":"1","email":"a"}}"#,
                "必须且只能提供一个字段（实际 2 个）",
            ),
            (r#"{"by":{"id":null}}"#, "不能为 null"),
        ] {
            let err = validate_graphql_variables_with_schema(
                "query Q($by: SearchBy) { search(by: $by) }",
                vars,
                &one_of_schema,
            )
            .unwrap_err();
            assert!(err.contains(needle), "{vars}: {err}");
        }
        let intro = crate::parse_graphql_introspection(&serde_json::json!({
            "data": {
                "__schema": {
                    "queryType": { "name": "Query" },
                    "types": [
                        {
                            "kind": "INPUT_OBJECT",
                            "name": "Pick",
                            "isOneOf": true,
                            "inputFields": [
                                { "name": "a", "type": { "kind": "SCALAR", "name": "String" } }
                            ]
                        },
                        { "kind": "OBJECT", "name": "Query", "fields": [] }
                    ]
                }
            }
        }))
        .expect("introspection oneOf schema");
        assert!(
            intro
                .types
                .iter()
                .find(|ty| ty.name == "Pick")
                .unwrap()
                .is_one_of
        );
    }

    #[test]
    fn graphql_fragment_names_cycles_and_usage_are_validated() {
        let err = validate_graphql_query(
            "query Q { ...F }\nfragment F on Query { a }\nfragment F on Query { b }",
        )
        .unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Field);
        assert!(err.message.contains("Fragment 名称 `F` 重复定义"), "{err}");
        assert_eq!(err.line, 3);

        let err = validate_graphql_query(
            "query Q { ...A }\nfragment A on Query { ...B }\nfragment B on Query { ...A }",
        )
        .unwrap_err();
        assert!(err.message.contains("Fragment 循环引用：A → B → A"), "{err}");
        let err = validate_graphql_query(
            "query Q { ...A }\nfragment A on Query { ...A }",
        )
        .unwrap_err();
        assert!(err.message.contains("Fragment 循环引用：A → A"), "{err}");

        let err =
            validate_graphql_query("query Q { ok }\nfragment Unused on Query { a }").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Field);
        assert!(err.message.contains("Fragment `Unused` 未被任何操作使用"), "{err}");
        assert_eq!(err.line, 2);

        assert!(validate_graphql_query(
            "query Q { ...A }\nfragment A on Query { ...B }\nfragment B on Query { ok }"
        )
        .is_ok());
        assert!(validate_graphql_query(
            "query Q { user { ...F } ... on Query { ...G } }\nfragment F on User { id }\nfragment G on Query { ok }"
        )
        .is_ok());

        let schema = crate::parse_graphql_sdl("type Query { ok: Boolean }").expect("schema");
        let err = validate_graphql_query_with_schema(
            "query Q { ok }\nfragment F on Query { ok }",
            &schema,
        )
        .unwrap_err();
        assert!(err.message.contains("Fragment `F` 未被任何操作使用"), "{err}");
        let err = validate_graphql_query_with_schema(
            "query Q { ...F }\nfragment F on Query { ...F }",
            &schema,
        )
        .unwrap_err();
        assert!(err.message.contains("Fragment 循环引用：F → F"), "{err}");
    }

    #[test]
    fn graphql_fragment_type_conditions_must_overlap_parent_type() {
        let schema = crate::parse_graphql_sdl(
            r#"
            interface Node { id: ID! }
            type User implements Node { id: ID!, name: String }
            type Post implements Node { id: ID!, title: String }
            union SearchResult = User | Post
            scalar DateTime
            type Query {
              node: Node
              user: User
              post: Post
              search: [SearchResult]
            }
            "#,
        )
        .expect("schema");
        let user = schema_type(&schema, "User").unwrap();
        assert_eq!(user.interfaces, vec!["Node".to_string()]);
        let search = schema_type(&schema, "SearchResult").unwrap();
        assert_eq!(
            search.possible_types,
            vec!["User".to_string(), "Post".to_string()]
        );

        for query in [
            "{ node { ... on User { name } ... on Node { id } } }",
            "{ search { ... on User { name } ... on Post { title } } }",
            "{ user { ...NodeFields } } fragment NodeFields on Node { id }",
            "{ user { ... on Node { id } } }",
            "{ node { ... on SearchResult { __typename } } }",
        ] {
            assert!(
                validate_graphql_query_with_schema(query, &schema).is_ok(),
                "{query}"
            );
        }

        let cases = [
            (
                "{ user { ... on Post { title } } }",
                "Fragment 类型条件 `Post` 与父类型 `User` 不兼容",
            ),
            (
                "{ post { ...UserFields } } fragment UserFields on User { name }",
                "Fragment `UserFields` 的类型条件 `User` 与父类型 `Post` 不兼容",
            ),
            (
                "{ node { ... on DateTime { x } } }",
                "Fragment 类型条件 `DateTime` 必须是对象 / 接口 / 联合类型",
            ),
            (
                "{ node { ...DateFields } } fragment DateFields on DateTime { x }",
                "Fragment `DateFields` 的类型条件 `DateTime` 必须是对象 / 接口 / 联合类型",
            ),
        ];
        for (query, expected) in cases {
            let err = validate_graphql_query_with_schema(query, &schema).unwrap_err();
            assert_eq!(err.kind, GraphqlErrorKind::Field, "{query}");
            assert!(err.message.contains(expected), "{query}: {err}");
        }

        let intro = parse_graphql_introspection(&serde_json::json!({
            "data": {
                "__schema": {
                    "queryType": { "name": "Query" },
                    "types": [
                        {
                            "kind": "OBJECT",
                            "name": "Query",
                            "fields": [
                                { "name": "user", "args": [], "type": { "kind": "OBJECT", "name": "User" } }
                            ]
                        },
                        {
                            "kind": "OBJECT",
                            "name": "User",
                            "interfaces": [{ "name": "Node" }],
                            "fields": [
                                { "name": "id", "args": [], "type": { "kind": "SCALAR", "name": "ID" } }
                            ]
                        },
                        {
                            "kind": "OBJECT",
                            "name": "Post",
                            "interfaces": [{ "name": "Node" }],
                            "fields": [
                                { "name": "id", "args": [], "type": { "kind": "SCALAR", "name": "ID" } }
                            ]
                        },
                        {
                            "kind": "INTERFACE",
                            "name": "Node",
                            "possibleTypes": [{ "name": "User" }, { "name": "Post" }],
                            "fields": [
                                { "name": "id", "args": [], "type": { "kind": "SCALAR", "name": "ID" } }
                            ]
                        },
                        {
                            "kind": "UNION",
                            "name": "SearchResult",
                            "possibleTypes": [{ "name": "User" }, { "name": "Post" }]
                        }
                    ]
                }
            }
        }))
        .unwrap();
        assert!(validate_graphql_query_with_schema(
            "{ user { ...NodeFields } } fragment NodeFields on Node { id }",
            &intro
        )
        .is_ok());
        let err = validate_graphql_query_with_schema(
            "{ user { ... on Post { id } } }",
            &intro,
        )
        .unwrap_err();
        assert!(err.message.contains("不兼容"), "{err}");
    }

    #[test]
    fn graphql_field_merging_and_alias_conflicts_are_validated() {
        assert!(validate_graphql_query("{ user { id name } }").is_ok());
        assert!(validate_graphql_query("{ display: name display: name }").is_ok());
        assert!(validate_graphql_query(
            "{ user(a: 1, b: 2) { id } user(b: 2, a: 1) { id } }"
        )
        .is_ok());
        assert!(validate_graphql_query(
            "{ search(filter: {a: 1, b: 2}) { id } search(filter: {b: 2, a: 1}) { id } }"
        )
        .is_ok());
        assert!(validate_graphql_query("{ user { id } user { name } }").is_ok());

        let err = validate_graphql_query("{ same: a\nsame: b }").unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Field);
        assert!(err.message.contains("响应名 `same` 冲突"), "{err}");
        assert!(err.message.contains("`a` 与 `b`"), "{err}");

        let err =
            validate_graphql_query("{ user(id: 1) { id }\nuser(id: 2) { id } }").unwrap_err();
        assert!(
            err.message
                .contains("相同响应名 `user` 但参数不一致"),
            "{err}"
        );

        let err = validate_graphql_query("{ user { id } user }").unwrap_err();
        assert!(err.message.contains("子选择不一致"), "{err}");

        let err = validate_graphql_query("{ user { a: x } user { a: y } }").unwrap_err();
        assert!(err.message.contains("响应名 `a` 冲突"), "{err}");

        let err = validate_graphql_query("{ ...F\na: x } fragment F on Query { a: y }")
            .unwrap_err();
        assert!(err.message.contains("响应名 `a` 冲突"), "{err}");

        let schema = crate::parse_graphql_sdl(
            r#"
            type Dog { name: String nickname: String friend: Dog scores: [Int] }
            type Cat { name: String nickname: String friend: Cat scores: [Int] }
            union Pet = Dog | Cat
            type User { id: ID! name: String }
            type Query {
              pet: Pet
              user(id: ID!): User
            }
            "#,
        )
        .expect("schema");
        assert!(validate_graphql_query_with_schema(
            "{ pet { ... on Dog { name } ... on Cat { name } } }",
            &schema
        )
        .is_ok());
        assert!(validate_graphql_query_with_schema(
            "{ pet { ... on Dog { label: name } ... on Cat { label: nickname } } }",
            &schema
        )
        .is_ok());
        assert!(validate_graphql_query_with_schema(
            "{ pet { ... on Dog { label: friend { name } } ... on Cat { label: friend { name } } } }",
            &schema
        )
        .is_ok());
        assert!(validate_graphql_query_with_schema(
            "{ pet { ... on Dog { scores } ... on Cat { scores } } }",
            &schema
        )
        .is_ok());
        let err = validate_graphql_query_with_schema(
            "{ pet { ... on Dog { label: name label: nickname } } }",
            &schema,
        )
        .unwrap_err();
        assert!(err.message.contains("响应名 `label` 冲突"), "{err}");
        let err = validate_graphql_query_with_schema(
            "{ pet { ... on Dog { label: name } ... on Cat { label: scores } } }",
            &schema,
        )
        .unwrap_err();
        assert!(err.message.contains("返回类型不兼容"), "{err}");
        assert!(err.message.contains("`String` 与 `[Int]`"), "{err}");
        let schema_with_id = crate::parse_graphql_sdl(
            r#"
            type Dog { name: String friend: Dog }
            type Cat { age: Int friend: Cat }
            union Pet = Dog | Cat
            type Query { pet: Pet }
            "#,
        )
        .expect("schema");
        let err = validate_graphql_query_with_schema(
            "{ pet { ... on Dog { label: name } ... on Cat { label: age } } }",
            &schema_with_id,
        )
        .unwrap_err();
        assert!(err.message.contains("返回类型不兼容"), "{err}");
        assert!(err.message.contains("`String` 与 `Int`"), "{err}");
        let err = validate_graphql_query_with_schema(
            "{ user(id: \"1\") { p: id } user(id: \"1\") { p: name } }",
            &schema,
        )
        .unwrap_err();
        assert!(err.message.contains("响应名 `p` 冲突"), "{err}");
        let err = validate_graphql_query_with_schema(
            "{ user(id: \"1\") { id } user(id: \"2\") { id } }",
            &schema,
        )
        .unwrap_err();
        assert!(
            err.message
                .contains("相同响应名 `user` 但参数不一致"),
            "{err}"
        );
    }

    #[test]
    fn graphql_fields_and_arguments_validate_against_schema() {
        let schema = crate::parse_graphql_sdl(
            r#"
            enum Role { ADMIN USER }
            input FilterInput { active: Boolean!, limit: Int = 10, role: Role }
            type Post { id: ID!, title: String!, tags: [String!] }
            type Query {
              post(id: ID!, filter: FilterInput, limit: Int = 10, tags: [String!]): Post
              ok(flag: Boolean!): Boolean
              role: Role
            }
            "#,
        )
        .expect("schema");
        let valid = r#"
            query Q($id: ID!, $filter: FilterInput, $t: String!) {
              post(id: $id, filter: $filter, limit: 5, tags: [$t, "x"]) {
                id
                title
                ...PostFields
              }
              ok(flag: true)
              role
            }
            fragment PostFields on Post { id }
        "#;
        assert!(validate_graphql_query_with_schema(valid, &schema).is_ok());
        assert!(validate_graphql_query_with_schema(
            "query Q($id: ID = \"1\") { post(id: $id) { id } }",
            &schema
        )
        .is_ok());

        let cases: &[(&str, &str)] = &[
            ("{ missing }", "类型 `Query` 不存在字段 `missing`"),
            (
                "{ post(id: \"1\") { nope } }",
                "类型 `Post` 不存在字段 `nope`",
            ),
            (
                "{ post(id: \"1\") }",
                "字段 `post` 返回类型 `Post` 需要选择子字段",
            ),
            (
                "{ post(id: \"1\") { title { x } } }",
                "字段 `title` 返回类型 `String!` 不能选择子字段",
            ),
            ("{ post { id } }", "字段 `post` 缺少必填参数 `id`"),
            (
                "{ post(id: \"1\", nope: 2) { id } }",
                "字段 `post` 不支持参数 `nope`",
            ),
            (
                "{ post(id: \"1\", id: \"2\") { id } }",
                "字段 `post` 参数 `id` 重复",
            ),
            (
                "{ post(id: 1.5) { id } }",
                "字段 `post` 参数 `id` 类型不匹配（期望 ID!）：期望字符串或整数字面量",
            ),
            (
                "{ post(id: null) { id } }",
                "字段 `post` 参数 `id` 类型不匹配（期望 ID!）：类型 `ID!` 非空，不能为 null",
            ),
            (
                "{ post(id: \"1\", filter: {active: true, nope: 1}) { id } }",
                "输入对象 `FilterInput` 不存在字段 `nope`",
            ),
            (
                "{ post(id: \"1\", filter: {}) { id } }",
                "输入对象 `FilterInput` 缺少必填字段 `active`（类型 Boolean!）",
            ),
            (
                "{ post(id: $missing) { id } }",
                "未定义变量 `$missing`",
            ),
            (
                "query Q($id: Int!) { post(id: $id) { id } }",
                "变量 `$id` 的类型 `Int!` 不能用于期望 `ID!` 的位置",
            ),
            (
                "query Q($id: ID) { post(id: $id) { id } }",
                "变量 `$id` 的类型 `ID` 不能用于期望 `ID!` 的位置",
            ),
            (
                "query Q($t: Int!) { post(id: \"1\", tags: [$t]) { id } }",
                "变量 `$t` 的类型 `Int!` 不能用于期望 `String!` 的位置",
            ),
            (
                "{ post(id: \"1\") { ...Nope } }",
                "未知 Fragment `...Nope`",
            ),
            (
                "{ post(id: \"1\") { ... on Missing { id } } }",
                "Schema 中不存在类型 `Missing`",
            ),
            (
                "fragment F on Missing { id } query { post(id: \"1\") { ...F } }",
                "Fragment `F` 的类型条件 `Missing` 在 Schema 中不存在",
            ),
            (
                "fragment F on Post { nope } query { post(id: \"1\") { ...F } }",
                "类型 `Post` 不存在字段 `nope`",
            ),
            ("mutation { ok }", "Schema 缺少 mutation 根类型"),
        ];
        for (query, expected) in cases {
            let err = validate_graphql_query_with_schema(query, &schema).unwrap_err();
            assert_eq!(err.kind, GraphqlErrorKind::Field, "{query}");
            assert!(err.to_string().contains("GraphQL 字段错误"), "{query}: {err}");
            assert!(err.to_string().contains(expected), "{query}: {err}");
        }
        let err = validate_graphql_query_with_schema(
            "query Q($filter: FilterInput = {}) { post(id: \"1\", filter: $filter) { id } }",
            &schema,
        )
        .unwrap_err();
        assert_eq!(err.kind, GraphqlErrorKind::Variable, "{err}");
        assert!(
            err.to_string().contains("缺少必填字段 `active`"),
            "{err}"
        );
    }

    #[test]
    fn graphql_directive_argument_variables_validate_against_schema() {
        let schema = crate::parse_graphql_sdl(
            r#"
            directive @auth(role: String!, level: Int) on FIELD | QUERY | FRAGMENT_SPREAD | INLINE_FRAGMENT | FRAGMENT_DEFINITION
            type Query { ok: Boolean }
            "#,
        )
        .expect("schema");
        assert!(validate_graphql_query_with_schema(
            r#"query Q($role: String! = "user", $flag: Boolean!) {
                ok @auth(role: $role) @skip(if: $flag)
                ... on Query @auth(role: $role) { ok }
                ...F @auth(role: $role)
            }
            fragment F on Query @auth(role: $role) { ok }"#,
            &schema
        )
        .is_ok());
        let cases: &[(&str, &str)] = &[
            (
                "{ ok @auth(role: $missing) }",
                "指令 `@auth` 参数 `role`：未定义变量 `$missing`",
            ),
            (
                "query Q($role: String) { ok @auth(role: $role) }",
                "指令 `@auth` 参数 `role`：变量 `$role` 的类型 `String` 不能用于期望 `String!` 的位置",
            ),
            (
                "query Q($role: String) @auth(role: $role) { ok }",
                "指令 `@auth` 参数 `role`：变量 `$role` 的类型 `String`",
            ),
            (
                "query Q($flag: Int!) { ok @skip(if: $flag) }",
                "指令 `@skip` 参数 `if`：变量 `$flag` 的类型 `Int!` 不能用于期望 `Boolean!` 的位置",
            ),
            (
                "query Q($x: Int) { ...F @skip(if: $x) } fragment F on Query { ok }",
                "指令 `@skip` 参数 `if`：变量 `$x` 的类型 `Int`",
            ),
            (
                "query Q($role: String) { ok ... on Query @auth(role: $role) { ok } }",
                "指令 `@auth` 参数 `role`：变量 `$role` 的类型 `String`",
            ),
            (
                "query Q($role: String!) { ...F } fragment F on Query @auth(role: $missing) { ok }",
                "指令 `@auth` 参数 `role`：未定义变量 `$missing`",
            ),
        ];
        for (query, expected) in cases {
            let err = validate_graphql_query_with_schema(query, &schema).unwrap_err();
            assert_eq!(err.kind, GraphqlErrorKind::Directive, "{query}");
            assert!(err.to_string().contains(expected), "{query}: {err}");
        }
    }
}
