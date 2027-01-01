//! PRO-11: GraphQL SDL (schema definition language) parser.
//!
//! Supports common SDL documents (type / interface / input / enum / union /
//! scalar / schema / directive definitions and `extend` forms) and converts
//! them into the same [`GraphqlSchema`] model used by introspection, so field
//! hints and the schema browser work without a live endpoint.

use crate::graphql::{GraphqlSchema, GraphqlSchemaField, GraphqlSchemaType};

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

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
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

    fn skip_balanced_parens(&mut self) -> Result<(), String> {
        self.expect_punct('(')?;
        let mut depth = 1usize;
        while depth > 0 {
            if self.is_eof() {
                return Err(self.error("括号未闭合"));
            }
            match self.advance().kind {
                TokenKind::Punct('(') => depth += 1,
                TokenKind::Punct(')') => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn skip_directives(&mut self) -> Result<(), String> {
        while self.consume_punct('@') {
            self.expect_name()?;
            if self.peek_punct('(') {
                self.skip_balanced_parens()?;
            }
        }
        Ok(())
    }

    fn skip_value(&mut self) -> Result<(), String> {
        match self.peek().kind.clone() {
            TokenKind::String(_) | TokenKind::Number(_) | TokenKind::Name(_) => {
                self.advance();
                Ok(())
            }
            TokenKind::Punct('[') => {
                self.advance();
                while !self.consume_punct(']') {
                    if self.is_eof() {
                        return Err(self.error("列表默认值未闭合"));
                    }
                    self.skip_value()?;
                }
                Ok(())
            }
            TokenKind::Punct('{') => {
                self.advance();
                while !self.consume_punct('}') {
                    if self.is_eof() {
                        return Err(self.error("对象默认值未闭合"));
                    }
                    self.expect_name()?;
                    self.expect_punct(':')?;
                    self.skip_value()?;
                }
                Ok(())
            }
            TokenKind::Punct('$') => {
                self.advance();
                self.expect_name()?;
                Ok(())
            }
            _ => Err(self.error("期望默认值")),
        }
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

    fn parse_argument_definitions(&mut self) -> Result<String, String> {
        self.expect_punct('(')?;
        let mut args = Vec::new();
        while !self.consume_punct(')') {
            if self.is_eof() {
                return Err(self.error("参数列表未闭合"));
            }
            // Argument descriptions are not displayed by introspection hints.
            let _description = self.parse_description();
            let name = self.expect_name()?;
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            if self.consume_punct('=') {
                self.skip_value()?;
            }
            self.skip_directives()?;
            args.push(format!("{name}: {type_text}"));
        }
        Ok(args.join(", "))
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
            let args_text = if self.peek_punct('(') {
                self.parse_argument_definitions()?
            } else {
                String::new()
            };
            self.expect_punct(':')?;
            let type_text = self.parse_type_ref()?;
            self.skip_directives()?;
            fields.push(GraphqlSchemaField {
                name,
                description,
                type_text,
                args_text,
            });
        }
        Ok(fields)
    }

    fn parse_input_fields(&mut self) -> Result<Vec<GraphqlSchemaField>, String> {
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
            if self.consume_punct('=') {
                self.skip_value()?;
            }
            self.skip_directives()?;
            fields.push(GraphqlSchemaField {
                name,
                description,
                type_text,
                args_text: String::new(),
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
            self.skip_directives()?;
            values.push(GraphqlSchemaField {
                name,
                description,
                type_text: "enum".into(),
                args_text: String::new(),
            });
        }
        Ok(values)
    }

    fn parse_implements(&mut self) -> Result<(), String> {
        if self.peek_name() == Some("implements") {
            self.advance();
            self.consume_punct('&');
            self.expect_name()?;
            while self.consume_punct('&') {
                self.expect_name()?;
            }
        }
        Ok(())
    }

    fn parse_directive_definition(&mut self) -> Result<(), String> {
        self.expect_punct('@')?;
        self.expect_name()?;
        if self.peek_punct('(') {
            self.skip_balanced_parens()?;
        }
        if self.peek_name() == Some("repeatable") {
            self.advance();
        }
        let on = self.expect_name()?;
        if on != "on" {
            return Err(self.error("directive 定义缺少 `on`"));
        }
        self.expect_name()?;
        while self.consume_punct('|') {
            self.expect_name()?;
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
            existing.fields.append(&mut ty.fields);
            if existing.description.is_empty() {
                existing.description = ty.description;
            }
        } else if extend {
            return Err(self.error(format!("extend 的类型 `{}` 尚未定义", ty.name)));
        } else {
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
            match keyword.as_str() {
                "schema" => {
                    self.skip_directives()?;
                    self.expect_punct('{')?;
                    while !self.consume_punct('}') {
                        if self.is_eof() {
                            return Err(self.error("schema 定义未闭合"));
                        }
                        let op = self.expect_name()?;
                        self.expect_punct(':')?;
                        let type_name = self.expect_name()?;
                        match op.as_str() {
                            "query" => explicit_query = Some(type_name),
                            "mutation" => explicit_mutation = Some(type_name),
                            "subscription" => explicit_subscription = Some(type_name),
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
                    self.parse_implements()?;
                    self.skip_directives()?;
                    let fields = self.parse_fields()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: kind.into(),
                            description,
                            fields,
                        },
                    )?;
                }
                "input" => {
                    let name = self.expect_name()?;
                    self.skip_directives()?;
                    let fields = self.parse_input_fields()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "INPUT_OBJECT".into(),
                            description,
                            fields,
                        },
                    )?;
                }
                "enum" => {
                    let name = self.expect_name()?;
                    self.skip_directives()?;
                    let fields = self.parse_enum_values()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "ENUM".into(),
                            description,
                            fields,
                        },
                    )?;
                }
                "union" => {
                    let name = self.expect_name()?;
                    self.skip_directives()?;
                    if self.consume_punct('=') {
                        self.consume_punct('|');
                        self.expect_name()?;
                        while self.consume_punct('|') {
                            self.expect_name()?;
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
                        },
                    )?;
                }
                "scalar" => {
                    let name = self.expect_name()?;
                    self.skip_directives()?;
                    self.upsert_type(
                        &mut schema,
                        extend,
                        GraphqlSchemaType {
                            name,
                            kind: "SCALAR".into(),
                            description,
                            fields: Vec::new(),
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
    let mut parser = Parser { tokens, pos: 0 };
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
    }
}
