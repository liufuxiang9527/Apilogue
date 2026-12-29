//! GraphQL query validation, payload building and schema introspection helpers
//! (PRO-07 / PRO-11).

use serde_json::Value;

/// Validation error with 1-based line / column positions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphqlError {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

impl std::fmt::Display for GraphqlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GraphQL 语法错误：第 {} 行第 {} 列（{}）",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for GraphqlError {}

/* ----------------------------- lexer ----------------------------- */

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Name(String),
    Int,
    Float,
    Str,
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
            return Err(GraphqlError {
                message: "意外的字符 `.`（Fragment spread 需要三个点 `...`）".into(),
                line,
                column: col,
            });
        }
        if c == '"' {
            if i + 2 < chars.len() && chars[i + 1] == '"' && chars[i + 2] == '"' {
                // Block string.
                i += 3;
                col += 3;
                let mut closed = false;
                while i < chars.len() {
                    if chars[i] == '"'
                        && i + 2 < chars.len()
                        && chars[i + 1] == '"'
                        && chars[i + 2] == '"'
                    {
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
                    return Err(GraphqlError {
                        message: "块字符串未闭合".into(),
                        line: token_line,
                        column: token_col,
                    });
                }
                out.push(Token {
                    tok: Tok::Str,
                    line: token_line,
                    column: token_col,
                });
                continue;
            }
            i += 1;
            col += 1;
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '"' {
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
                                    return Err(GraphqlError {
                                        message: "字符串中的 \\u 转义需要 4 位十六进制数"
                                            .into(),
                                        line,
                                        column: col,
                                    });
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
                return Err(GraphqlError {
                    message: "字符串未闭合".into(),
                    line: token_line,
                    column: token_col,
                });
            }
            out.push(Token {
                tok: Tok::Str,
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
            out.push(Token {
                tok: if is_float { Tok::Float } else { Tok::Int },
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
        return Err(GraphqlError {
            message: format!("意外的字符 `{c}`"),
            line,
            column: col,
        });
    }
    out.push(Token {
        tok: Tok::Eof,
        line,
        column: col,
    });
    Ok(out)
}

/* ----------------------------- parser ----------------------------- */

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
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
            Tok::Str => "字符串".into(),
            Tok::Int => "整数".into(),
            Tok::Float => "小数".into(),
            Tok::Eof => "文档结尾".into(),
        }
    }

    fn err_at<T>(&self, t: &Token, message: impl Into<String>) -> Result<T, GraphqlError> {
        Err(GraphqlError {
            message: message.into(),
            line: t.line,
            column: t.column,
        })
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
            return self.parse_selection_set();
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
        self.bump();
        if matches!(self.peek_tok(), Tok::Name(_)) {
            self.bump();
        }
        if self.at_punct('(') {
            self.parse_variable_definitions()?;
        }
        self.parse_directives()?;
        self.parse_selection_set()
    }

    fn parse_variable_definitions(&mut self) -> Result<(), GraphqlError> {
        self.expect_punct('(')?;
        if self.at_punct(')') {
            let t = self.peek().clone();
            return self.err_at(&t, "变量定义列表不能为空");
        }
        while !self.at_punct(')') {
            self.ensure_not_eof("变量定义或 `)`")?;
            self.expect_punct('$')?;
            self.expect_name("变量名")?;
            self.expect_punct(':')?;
            self.parse_type()?;
            if self.at_punct('=') {
                self.bump();
                self.parse_value()?;
            }
            self.parse_directives()?;
        }
        self.expect_punct(')')
    }

    fn parse_type(&mut self) -> Result<(), GraphqlError> {
        if self.at_punct('[') {
            self.bump();
            self.ensure_not_eof("类型")?;
            self.parse_type()?;
            self.expect_punct(']')?;
        } else {
            self.expect_name("类型名")?;
        }
        if self.at_punct('!') {
            self.bump();
        }
        Ok(())
    }

    fn parse_fragment(&mut self) -> Result<(), GraphqlError> {
        self.bump(); // `fragment`
        self.expect_name("Fragment 名称")?;
        if !self.at_name("on") {
            let t = self.peek().clone();
            return self.err_at(
                &t,
                format!("期望 `on`，实际为 {}", Self::describe(&t.tok)),
            );
        }
        self.bump();
        self.expect_name("类型名")?;
        self.parse_directives()?;
        self.parse_selection_set()
    }

    fn parse_selection_set(&mut self) -> Result<(), GraphqlError> {
        self.expect_punct('{')?;
        if self.at_punct('}') {
            let t = self.peek().clone();
            return self.err_at(&t, "Selection set 不能为空");
        }
        while !self.at_punct('}') {
            self.ensure_not_eof("`}`")?;
            self.parse_selection()?;
        }
        self.expect_punct('}')
    }

    fn parse_selection(&mut self) -> Result<(), GraphqlError> {
        if matches!(self.peek_tok(), Tok::Spread) {
            self.bump();
            self.ensure_not_eof("Fragment 名称 / `on` / `{`")?;
            if self.at_name("on") {
                self.bump();
                self.expect_name("类型名")?;
                self.parse_directives()?;
                return self.parse_selection_set();
            }
            if self.at_punct('@') {
                self.parse_directives()?;
                return self.parse_selection_set();
            }
            if self.at_punct('{') {
                return self.parse_selection_set();
            }
            self.expect_name("Fragment 名称")?;
            self.parse_directives()?;
            return Ok(());
        }
        self.expect_name("字段名")?;
        if self.at_punct(':') {
            self.bump();
            self.expect_name("字段名")?;
        }
        if self.at_punct('(') {
            self.parse_arguments()?;
        }
        self.parse_directives()?;
        if self.at_punct('{') {
            self.parse_selection_set()?;
        }
        Ok(())
    }

    fn parse_arguments(&mut self) -> Result<(), GraphqlError> {
        self.expect_punct('(')?;
        if self.at_punct(')') {
            let t = self.peek().clone();
            return self.err_at(&t, "参数列表不能为空");
        }
        while !self.at_punct(')') {
            self.ensure_not_eof("参数或 `)`")?;
            self.expect_name("参数名")?;
            self.expect_punct(':')?;
            self.parse_value()?;
        }
        self.expect_punct(')')
    }

    fn parse_directives(&mut self) -> Result<(), GraphqlError> {
        while self.at_punct('@') {
            self.bump();
            self.expect_name("指令名")?;
            if self.at_punct('(') {
                self.parse_arguments()?;
            }
        }
        Ok(())
    }

    fn parse_value(&mut self) -> Result<(), GraphqlError> {
        match self.peek_tok().clone() {
            Tok::Punct('$') => {
                self.bump();
                self.expect_name("变量名")?;
                Ok(())
            }
            Tok::Int | Tok::Float | Tok::Str | Tok::Name(_) => {
                self.bump();
                Ok(())
            }
            Tok::Punct('[') => {
                self.bump();
                while !self.at_punct(']') {
                    self.ensure_not_eof("`]`")?;
                    self.parse_value()?;
                }
                self.expect_punct(']')
            }
            Tok::Punct('{') => {
                self.bump();
                while !self.at_punct('}') {
                    self.ensure_not_eof("对象字段或 `}`")?;
                    self.expect_name("对象字段名")?;
                    self.expect_punct(':')?;
                    self.parse_value()?;
                }
                self.expect_punct('}')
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

/// Validate a GraphQL executable document (query / mutation / subscription /
/// fragment definitions). Returns the first syntax error with its position.
pub fn validate_graphql_query(source: &str) -> Result<(), GraphqlError> {
    let tokens = tokenize(source)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_document()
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
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlSchemaType {
    pub name: String,
    pub kind: String,
    pub description: String,
    pub fields: Vec<GraphqlSchemaField>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct GraphqlSchemaField {
    pub name: String,
    pub description: String,
    pub type_text: String,
    pub args_text: String,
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
                    let args_text = f
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|args| {
                            args.iter()
                                .filter_map(|a| {
                                    let an = a.get("name").and_then(Value::as_str)?;
                                    let at = a
                                        .get("type")
                                        .map(format_type_ref)
                                        .unwrap_or_else(|| "?".into());
                                    Some(format!("{an}: {at}"))
                                })
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
                    fields.push(GraphqlSchemaField {
                        name: fname,
                        description: f
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        type_text,
                        args_text,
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
                    });
                }
            }
            types.push(GraphqlSchemaType {
                name,
                kind,
                description,
                fields,
            });
        }
    }
    types.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(GraphqlSchema {
        query_type: name_of("queryType"),
        mutation_type: name_of("mutationType"),
        subscription_type: name_of("subscriptionType"),
        types,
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
}
