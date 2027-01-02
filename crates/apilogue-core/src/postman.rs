//! Postman Collection v2.0 / v2.1 import parser (IO-01).
//!
//! The parser is pure (no disk / no UI): it turns the exported JSON into a
//! flattened [`PostmanCollection`] that keeps folder paths on each request,
//! collection-level variables and auth, request bodies (raw / urlencoded /
//! formdata / file / graphql), pre-request and test scripts, and warnings for
//! anything that has to be downgraded.

use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanCollection {
    pub name: String,
    pub description: String,
    pub schema: String,
    /// Number of folders encountered (requests are flattened in traversal order).
    pub folders: usize,
    /// Collection-level scripts (`event` on the collection root).
    pub pre_request_script: String,
    pub test_script: String,
    pub requests: Vec<PostmanRequest>,
    pub variables: Vec<PostmanVariable>,
    pub auth: Option<PostmanAuth>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanVariable {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanFormField {
    pub key: String,
    pub value: String,
    pub is_file: bool,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostmanAuth {
    /// Explicit `noauth` (overrides an inherited collection auth).
    NoAuth,
    Bearer { token: String },
    Basic { username: String, password: String },
    ApiKey { key: String, value: String, in_query: bool },
    Unsupported { kind: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PostmanBody {
    #[default]
    None,
    Raw {
        content_type: String,
        content: String,
    },
    FormData {
        fields: Vec<PostmanFormField>,
    },
    UrlEncoded {
        fields: Vec<PostmanFormField>,
    },
    File {
        path: String,
    },
    Graphql {
        query: String,
        variables: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanResponse {
    pub name: String,
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub elapsed_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostmanRequest {
    pub name: String,
    /// Item-level description (Markdown, REQ-17 mapping).
    pub description: String,
    /// Enclosing folder names from outermost to innermost.
    pub folder: Vec<String>,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: PostmanBody,
    /// Effective auth (request-level, or inherited collection auth).
    pub auth: Option<PostmanAuth>,
    pub timeout_ms: Option<u64>,
    pub follow_redirects: bool,
    pub pre_request_script: String,
    pub test_script: String,
    /// Saved example responses (`response[]` in Postman v2.x).
    pub responses: Vec<PostmanResponse>,
}

impl Default for PostmanRequest {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            folder: Vec::new(),
            method: "GET".into(),
            url: String::new(),
            headers: Vec::new(),
            body: PostmanBody::None,
            auth: None,
            timeout_ms: None,
            follow_redirects: true,
            pre_request_script: String::new(),
            test_script: String::new(),
            responses: Vec::new(),
        }
    }
}

/// Parse a Postman Collection v2.0 / v2.1 JSON document.
pub fn parse_postman_collection(json: &str) -> Result<PostmanCollection, String> {
    let root: Value =
        serde_json::from_str(json).map_err(|e| format!("JSON 解析失败：{e}"))?;
    let obj = root
        .as_object()
        .ok_or_else(|| "不是有效的 Postman Collection 文件：顶层必须是 JSON 对象".to_string())?;

    if obj.contains_key("requests") && !obj.contains_key("item") {
        return Err(
            "仅支持 Postman Collection v2.0 / v2.1；检测到 v1 格式，请先在 Postman 中升级导出"
                .to_string(),
        );
    }
    let info = obj
        .get("info")
        .and_then(Value::as_object)
        .ok_or_else(|| "不是有效的 Postman Collection 文件：缺少 info 对象".to_string())?;
    let schema = info
        .get("schema")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if schema.contains("v1.0.0") {
        return Err(
            "仅支持 Postman Collection v2.0 / v2.1；检测到 v1.0.0，请先在 Postman 中升级导出"
                .to_string(),
        );
    }
    let items = obj
        .get("item")
        .and_then(Value::as_array)
        .ok_or_else(|| "不是有效的 Postman Collection 文件：缺少 item 数组".to_string())?;

    let name = info
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Postman 导入")
        .to_string();
    let description = parse_description_text(info.get("description"));

    let mut warnings: Vec<String> = Vec::new();
    if !schema.is_empty()
        && !schema.contains("v2.0.0")
        && !schema.contains("v2.1.0")
    {
        warnings.push(format!(
            "未识别的 Postman schema `{schema}`，已尽力按 v2.1 解析"
        ));
    }

    let collection_auth = obj
        .get("auth")
        .and_then(|auth| parse_auth(auth, &mut warnings));
    let variables = parse_variables(obj.get("variable"));
    let (pre_request_script, test_script) = parse_scripts(obj.get("event"));

    let mut collection = PostmanCollection {
        name,
        description,
        schema,
        folders: 0,
        pre_request_script,
        test_script,
        requests: Vec::new(),
        variables,
        auth: collection_auth.clone(),
        warnings,
    };
    let inherited = collection_auth.as_ref();
    collect_items(items, &mut Vec::new(), inherited, &mut collection, 0);
    if collection.requests.is_empty() {
        collection
            .warnings
            .push("集合中没有可导入的请求".to_string());
    }
    Ok(collection)
}

fn collect_items(
    items: &[Value],
    folders: &mut Vec<String>,
    inherited: Option<&PostmanAuth>,
    collection: &mut PostmanCollection,
    depth: usize,
) {
    if depth > 16 {
        collection
            .warnings
            .push("文件夹嵌套超过 16 层，已忽略更深层内容".to_string());
        return;
    }
    for item in items {
        let Some(obj) = item.as_object() else {
            collection
                .warnings
                .push("遇到无效的 item 条目，已跳过".to_string());
            continue;
        };
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if let Some(request_val) = obj.get("request") {
            let follow = obj
                .get("protocolProfileBehavior")
                .and_then(|p| p.get("followRedirects"))
                .and_then(Value::as_bool);
            let item_description = parse_description_text(obj.get("description"));
            match parse_request(
                &name,
                &item_description,
                request_val,
                folders,
                inherited,
                obj.get("event"),
                parse_responses(obj.get("response")),
                follow,
                &mut collection.warnings,
            ) {
                Some(req) => collection.requests.push(req),
                None => collection
                    .warnings
                    .push(format!("请求 `{}` 格式无效，已跳过", display_name(&name, folders))),
            }
        } else if let Some(children) = obj.get("item").and_then(Value::as_array) {
            collection.folders += 1;
            let folder_name = if name.is_empty() {
                format!("文件夹 {}", collection.folders)
            } else {
                name
            };
            folders.push(folder_name);
            collect_items(children, folders, inherited, collection, depth + 1);
            folders.pop();
        } else {
            collection
                .warnings
                .push(format!("条目 `{name}` 既不是请求也不是文件夹，已跳过"));
        }
    }
}

fn display_name(name: &str, folders: &[String]) -> String {
    if folders.is_empty() {
        name.to_string()
    } else if name.is_empty() {
        folders.join(" / ")
    } else {
        format!("{} / {}", folders.join(" / "), name)
    }
}

/// Postman v2.1 descriptions may be a plain string or `{ "content": "…" }`.
fn parse_description_text(value: Option<&Value>) -> String {
    value
        .and_then(|d| {
            d.as_str()
                .or_else(|| d.get("content").and_then(Value::as_str))
        })
        .unwrap_or("")
        .to_string()
}

fn parse_responses(value: Option<&Value>) -> Vec<PostmanResponse> {
    let Some(entries) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let status = obj
            .get("code")
            .and_then(|v| {
                v.as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            })
            .unwrap_or(200) as u16;
        let status_text = obj
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let headers = parse_headers(obj.get("header"));
        let body = obj
            .get("body")
            .and_then(value_as_string)
            .unwrap_or_default();
        let elapsed_ms = obj.get("responseTime").and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        });
        out.push(PostmanResponse {
            name,
            status,
            status_text,
            headers,
            body,
            elapsed_ms,
        });
    }
    out
}

fn parse_request(
    name: &str,
    item_description: &str,
    request: &Value,
    folders: &[String],
    inherited: Option<&PostmanAuth>,
    item_event: Option<&Value>,
    responses: Vec<PostmanResponse>,
    follow_override: Option<bool>,
    warnings: &mut Vec<String>,
) -> Option<PostmanRequest> {
    let (method, url, headers, body, own_auth, timeout_ms, request_event) =
        if let Some(url_str) = request.as_str() {
            (
                "GET".to_string(),
                url_str.trim().to_string(),
                Vec::new(),
                PostmanBody::None,
                None,
                None,
                None,
            )
        } else {
            let obj = request.as_object()?;
            let method = obj
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET")
                .trim()
                .to_ascii_uppercase();
            let mut url = parse_url(obj.get("url"));
            if url.is_empty() {
                warnings.push(format!(
                    "请求 `{}` 缺少 URL，已按空 URL 导入",
                    display_name(name, folders)
                ));
                url = String::new();
            }
            let headers = parse_headers(obj.get("header"));
            let body = parse_body(obj.get("body"), warnings);
            let own_auth = obj.get("auth").and_then(|a| parse_auth(a, warnings));
            let timeout_ms = obj
                .get("timeout")
                .and_then(Value::as_u64)
                .filter(|ms| *ms > 0);
            (
                method,
                url,
                headers,
                body,
                own_auth,
                timeout_ms,
                obj.get("event"),
            )
        };

    let effective_auth = match own_auth {
        Some(PostmanAuth::NoAuth) => None,
        Some(auth) => Some(auth),
        None => inherited
            .filter(|a| !matches!(a, PostmanAuth::NoAuth))
            .cloned(),
    };

    let mut pre_request_script = String::new();
    let mut test_script = String::new();
    for event in [item_event, request_event].into_iter().flatten() {
        let (pre, test) = parse_scripts(Some(event));
        if !pre.is_empty() {
            if !pre_request_script.is_empty() {
                pre_request_script.push_str("\n\n");
            }
            pre_request_script.push_str(&pre);
        }
        if !test.is_empty() {
            if !test_script.is_empty() {
                test_script.push_str("\n\n");
            }
            test_script.push_str(&test);
        }
    }

    let name = if name.is_empty() {
        url.rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("未命名请求")
            .to_string()
    } else {
        name.to_string()
    };
    let method = if method.is_empty() {
        "GET".to_string()
    } else {
        method
    };

    let description = if item_description.trim().is_empty() {
        parse_description_text(request.get("description"))
    } else {
        item_description.to_string()
    };

    Some(PostmanRequest {
        name,
        description,
        folder: folders.to_vec(),
        method,
        url,
        headers,
        body,
        auth: effective_auth,
        timeout_ms,
        follow_redirects: follow_override.unwrap_or(true),
        pre_request_script,
        test_script,
        responses,
    })
}

fn parse_auth(value: &Value, warnings: &mut Vec<String>) -> Option<PostmanAuth> {
    let obj = value.as_object()?;
    let kind = obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let field = |group: &str, key: &str| -> String {
        obj.get(group)
            .and_then(Value::as_array)
            .and_then(|entries| {
                entries.iter().find(|entry| {
                    entry.get("key").and_then(Value::as_str) == Some(key)
                })
            })
            .and_then(|entry| entry.get("value"))
            .and_then(value_as_string)
            .unwrap_or_default()
    };
    match kind.as_str() {
        "" | "noauth" => Some(PostmanAuth::NoAuth),
        "bearer" => Some(PostmanAuth::Bearer {
            token: field("bearer", "token"),
        }),
        "basic" => Some(PostmanAuth::Basic {
            username: field("basic", "username"),
            password: field("basic", "password"),
        }),
        "apikey" => {
            let location = field("apikey", "in");
            Some(PostmanAuth::ApiKey {
                key: field("apikey", "key"),
                value: field("apikey", "value"),
                in_query: location.eq_ignore_ascii_case("query"),
            })
        }
        other => {
            warnings.push(format!(
                "暂不支持认证类型 `{other}`，相关请求将按无认证导入"
            ));
            Some(PostmanAuth::Unsupported {
                kind: other.to_string(),
            })
        }
    }
}

fn value_as_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn parse_variables(value: Option<&Value>) -> Vec<PostmanVariable> {
    let Some(entries) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let obj = entry.as_object()?;
            if obj
                .get("disabled")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return None;
            }
            let key = obj
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if key.is_empty() {
                return None;
            }
            let value = obj
                .get("value")
                .and_then(value_as_string)
                .unwrap_or_default();
            Some(PostmanVariable { key, value })
        })
        .collect()
}

fn parse_headers(value: Option<&Value>) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    match value {
        Some(Value::Array(entries)) => {
            for entry in entries {
                let Some(obj) = entry.as_object() else {
                    continue;
                };
                if obj
                    .get("disabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    continue;
                }
                let key = obj
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if key.is_empty() {
                    continue;
                }
                let val = obj
                    .get("value")
                    .and_then(value_as_string)
                    .unwrap_or_default();
                headers.push((key, val));
            }
        }
        Some(Value::String(raw)) => {
            for line in raw.lines() {
                if let Some((key, val)) = line.split_once(':') {
                    let key = key.trim();
                    if !key.is_empty() {
                        headers.push((key.to_string(), val.trim().to_string()));
                    }
                }
            }
        }
        _ => {}
    }
    headers
}

fn parse_url(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(raw) = value.as_str() {
        return raw.trim().to_string();
    }
    let Some(obj) = value.as_object() else {
        return String::new();
    };
    if let Some(raw) = obj.get("raw").and_then(Value::as_str) {
        if !raw.trim().is_empty() {
            return raw.trim().to_string();
        }
    }
    let protocol = obj
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("https");
    let host = match obj.get("host") {
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("."),
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    };
    let path = match obj.get("path") {
        Some(Value::Array(parts)) => {
            let joined = parts
                .iter()
                .map(|part| match part {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                })
                .collect::<Vec<_>>()
                .join("/");
            if joined.is_empty() {
                String::new()
            } else {
                format!("/{joined}")
            }
        }
        Some(Value::String(s)) => {
            if s.starts_with('/') {
                s.clone()
            } else {
                format!("/{s}")
            }
        }
        _ => String::new(),
    };
    let mut url = if host.is_empty() {
        path
    } else {
        format!("{protocol}://{host}{path}")
    };
    if let Some(query) = obj.get("query").and_then(Value::as_array) {
        let pairs: Vec<String> = query
            .iter()
            .filter_map(|entry| {
                let q = entry.as_object()?;
                if q.get("disabled").and_then(Value::as_bool).unwrap_or(false) {
                    return None;
                }
                let key = q.get("key").and_then(Value::as_str).unwrap_or("");
                if key.is_empty() {
                    return None;
                }
                let val = q
                    .get("value")
                    .and_then(value_as_string)
                    .unwrap_or_default();
                Some(format!("{key}={val}"))
            })
            .collect();
        if !pairs.is_empty() && !url.is_empty() {
            url.push(if url.contains('?') { '&' } else { '?' });
            url.push_str(&pairs.join("&"));
        }
    }
    url
}

fn parse_body(value: Option<&Value>, warnings: &mut Vec<String>) -> PostmanBody {
    let Some(obj) = value.and_then(Value::as_object) else {
        return PostmanBody::None;
    };
    let mode = obj
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("none")
        .to_ascii_lowercase();
    match mode.as_str() {
        "" | "none" => PostmanBody::None,
        "raw" => {
            let content = obj
                .get("raw")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let language = obj
                .get("options")
                .and_then(|o| o.get("raw"))
                .and_then(|r| r.get("language"))
                .and_then(Value::as_str)
                .unwrap_or("text")
                .to_ascii_lowercase();
            let content_type = match language.as_str() {
                "json" => "application/json",
                "xml" => "application/xml",
                "html" => "text/html; charset=utf-8",
                "javascript" => "application/javascript",
                _ => "text/plain; charset=utf-8",
            };
            PostmanBody::Raw {
                content_type: content_type.to_string(),
                content,
            }
        }
        "urlencoded" => {
            let fields = obj
                .get("urlencoded")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| parse_form_field(entry, false, warnings))
                        .collect()
                })
                .unwrap_or_default();
            PostmanBody::UrlEncoded { fields }
        }
        "formdata" => {
            let fields = obj
                .get("formdata")
                .and_then(Value::as_array)
                .map(|entries| {
                    entries
                        .iter()
                        .filter_map(|entry| parse_form_field(entry, true, warnings))
                        .collect()
                })
                .unwrap_or_default();
            PostmanBody::FormData { fields }
        }
        "file" => {
            let path = obj
                .get("file")
                .and_then(|f| f.get("src"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            PostmanBody::File { path }
        }
        "graphql" => {
            let graphql = obj.get("graphql");
            let query = graphql
                .and_then(|g| g.get("query"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let variables = graphql
                .and_then(|g| g.get("variables"))
                .and_then(|v| v.as_str().map(str::to_string).or_else(|| v.is_object().then(|| v.to_string())))
                .unwrap_or_default();
            PostmanBody::Graphql { query, variables }
        }
        other => {
            warnings.push(format!(
                "不支持的请求体模式 `{other}`，已按无请求体导入"
            ));
            PostmanBody::None
        }
    }
}

fn parse_form_field(
    entry: &Value,
    is_formdata: bool,
    warnings: &mut Vec<String>,
) -> Option<PostmanFormField> {
    let obj = entry.as_object()?;
    let disabled = obj
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let key = obj
        .get("key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let is_file = is_formdata
        && obj
            .get("type")
            .and_then(Value::as_str)
            .map(|t| t.eq_ignore_ascii_case("file"))
            .unwrap_or(false);
    let value = if is_file {
        match obj.get("src") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(items)) => {
                if items.len() > 1 {
                    warnings.push(format!(
                        "文件字段 `{key}` 包含多个文件，仅导入第一个"
                    ));
                }
                items
                    .iter()
                    .find_map(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
            _ => String::new(),
        }
    } else {
        obj.get("value").and_then(value_as_string).unwrap_or_default()
    };
    if key.is_empty() && value.is_empty() && !is_file {
        return None;
    }
    Some(PostmanFormField {
        key,
        value,
        is_file,
        enabled: !disabled,
    })
}

fn parse_scripts(value: Option<&Value>) -> (String, String) {
    let mut pre: Vec<String> = Vec::new();
    let mut test: Vec<String> = Vec::new();
    let Some(events) = value.and_then(Value::as_array) else {
        return (String::new(), String::new());
    };
    for event in events {
        if event
            .get("disabled")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let listen = event
            .get("listen")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let exec = match event.get("script").and_then(|s| s.get("exec")) {
            Some(Value::Array(lines)) => lines
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
            Some(Value::String(s)) => s.clone(),
            _ => continue,
        };
        if exec.trim().is_empty() {
            continue;
        }
        if listen == "prerequest" {
            pre.push(exec);
        } else if listen == "test" {
            test.push(exec);
        }
    }
    (pre.join("\n\n"), test.join("\n\n"))
}

/// Serialize a flattened collection as a Postman Collection v2.1 document (IO-03).
///
/// Folders are flattened into item names (`folder / name`), while request
/// scripts, auth, timeout, redirect behavior and all body kinds (raw / form-data
/// / urlencoded / binary / graphql) are preserved so the output can be imported
/// back by [`parse_postman_collection`] or by Postman itself.
pub fn export_postman_collection(collection: &PostmanCollection) -> String {
    let name = if collection.name.trim().is_empty() {
        "Apilogue 导出集合"
    } else {
        collection.name.trim()
    };
    let mut root = serde_json::Map::new();
    root.insert(
        "info".into(),
        json!({
            "name": name,
            "description": collection.description,
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json",
        }),
    );
    if !collection.variables.is_empty() {
        let variables: Vec<Value> = collection
            .variables
            .iter()
            .map(|v| json!({ "key": v.key, "value": v.value, "type": "string" }))
            .collect();
        root.insert("variable".into(), Value::Array(variables));
    }
    if let Some(auth) = collection.auth.as_ref().and_then(export_auth) {
        root.insert("auth".into(), auth);
    }
    let events = export_events(&collection.pre_request_script, &collection.test_script);
    if !events.is_empty() {
        root.insert("event".into(), Value::Array(events));
    }
    let items: Vec<Value> = collection.requests.iter().map(export_request_item).collect();
    root.insert("item".into(), Value::Array(items));
    // AUTO-06: stable pretty JSON with one trailing newline (Git-friendly diff).
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
    )
}

fn export_events(pre: &str, test: &str) -> Vec<Value> {
    let mut events = Vec::new();
    if !pre.trim().is_empty() {
        events.push(json!({
            "listen": "prerequest",
            "script": { "type": "text/javascript", "exec": [pre] }
        }));
    }
    if !test.trim().is_empty() {
        events.push(json!({
            "listen": "test",
            "script": { "type": "text/javascript", "exec": [test] }
        }));
    }
    events
}

fn export_request_item(request: &PostmanRequest) -> Value {
    let name = if request.folder.is_empty() {
        request.name.clone()
    } else {
        display_name(&request.name, &request.folder)
    };
    let headers: Vec<Value> = request
        .headers
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": value, "type": "text" }))
        .collect();
    let mut req_obj = serde_json::Map::new();
    req_obj.insert("method".into(), json!(request.method));
    req_obj.insert("header".into(), Value::Array(headers));
    req_obj.insert("url".into(), json!(request.url));
    if let Some(body) = export_body(&request.body) {
        req_obj.insert("body".into(), body);
    }
    if let Some(auth) = request.auth.as_ref().and_then(export_auth) {
        req_obj.insert("auth".into(), auth);
    }
    if let Some(timeout_ms) = request.timeout_ms {
        req_obj.insert("timeout".into(), json!(timeout_ms));
    }

    let mut item = serde_json::Map::new();
    item.insert("name".into(), json!(name));
    if !request.description.trim().is_empty() {
        item.insert("description".into(), json!(request.description));
    }
    item.insert("request".into(), Value::Object(req_obj));
    let events = export_events(&request.pre_request_script, &request.test_script);
    if !events.is_empty() {
        item.insert("event".into(), Value::Array(events));
    }
    if !request.follow_redirects {
        item.insert(
            "protocolProfileBehavior".into(),
            json!({ "followRedirects": false }),
        );
    }
    if !request.responses.is_empty() {
        item.insert(
            "response".into(),
            Value::Array(request.responses.iter().map(export_response).collect()),
        );
    }
    Value::Object(item)
}

fn export_response(response: &PostmanResponse) -> Value {
    let headers: Vec<Value> = response
        .headers
        .iter()
        .map(|(key, value)| json!({ "key": key, "value": value, "type": "text" }))
        .collect();
    let mut obj = serde_json::Map::new();
    obj.insert("name".into(), json!(response.name));
    obj.insert("status".into(), json!(response.status_text));
    obj.insert("code".into(), json!(response.status));
    obj.insert("_postman_previewlanguage".into(), json!("text"));
    obj.insert("header".into(), Value::Array(headers));
    obj.insert("body".into(), json!(response.body));
    if let Some(ms) = response.elapsed_ms {
        obj.insert("responseTime".into(), json!(ms));
    }
    Value::Object(obj)
}

fn export_body(body: &PostmanBody) -> Option<Value> {
    match body {
        PostmanBody::None => None,
        PostmanBody::Raw {
            content_type,
            content,
        } => {
            let ct = content_type.to_ascii_lowercase();
            let language = if ct.contains("json") {
                "json"
            } else if ct.contains("xml") {
                "xml"
            } else if ct.contains("html") {
                "html"
            } else if ct.contains("javascript") || ct.contains("ecmascript") {
                "javascript"
            } else {
                "text"
            };
            Some(json!({
                "mode": "raw",
                "raw": content,
                "options": { "raw": { "language": language } }
            }))
        }
        PostmanBody::FormData { fields } => {
            let entries: Vec<Value> = fields
                .iter()
                .map(|f| {
                    if f.is_file {
                        json!({
                            "key": f.key,
                            "type": "file",
                            "src": f.value,
                            "disabled": !f.enabled
                        })
                    } else {
                        json!({
                            "key": f.key,
                            "value": f.value,
                            "type": "text",
                            "disabled": !f.enabled
                        })
                    }
                })
                .collect();
            Some(json!({ "mode": "formdata", "formdata": entries }))
        }
        PostmanBody::UrlEncoded { fields } => {
            let entries: Vec<Value> = fields
                .iter()
                .map(|f| {
                    json!({
                        "key": f.key,
                        "value": f.value,
                        "disabled": !f.enabled
                    })
                })
                .collect();
            Some(json!({ "mode": "urlencoded", "urlencoded": entries }))
        }
        PostmanBody::File { path } => Some(json!({
            "mode": "file",
            "file": { "src": path }
        })),
        PostmanBody::Graphql { query, variables } => Some(json!({
            "mode": "graphql",
            "graphql": { "query": query, "variables": variables }
        })),
    }
}

fn export_auth(auth: &PostmanAuth) -> Option<Value> {
    match auth {
        PostmanAuth::NoAuth => Some(json!({ "type": "noauth" })),
        PostmanAuth::Bearer { token } => Some(json!({
            "type": "bearer",
            "bearer": [{ "key": "token", "value": token, "type": "string" }]
        })),
        PostmanAuth::Basic { username, password } => Some(json!({
            "type": "basic",
            "basic": [
                { "key": "username", "value": username, "type": "string" },
                { "key": "password", "value": password, "type": "string" }
            ]
        })),
        PostmanAuth::ApiKey {
            key,
            value,
            in_query,
        } => Some(json!({
            "type": "apikey",
            "apikey": [
                { "key": "key", "value": key, "type": "string" },
                { "key": "value", "value": value, "type": "string" },
                { "key": "in", "value": if *in_query { "query" } else { "header" }, "type": "string" }
            ]
        })),
        PostmanAuth::Unsupported { kind } => Some(json!({ "type": kind })),
    }
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_collection() -> Value {
        json!({
            "info": {
                "name": "用户服务",
                "description": "用户相关接口",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "auth": {
                "type": "bearer",
                "bearer": [{ "key": "token", "value": "{{token}}", "type": "string" }]
            },
            "variable": [
                { "key": "base_url", "value": "https://api.example.com" },
                { "key": "disabled_var", "value": "x", "disabled": true }
            ],
            "item": [
                {
                    "name": "用户",
                    "item": [
                        {
                            "name": "获取用户列表",
                            "request": {
                                "method": "GET",
                                "url": "{{base_url}}/v1/users?page=1",
                                "header": [
                                    { "key": "Accept", "value": "application/json" },
                                    { "key": "X-Off", "value": "no", "disabled": true }
                                ]
                            },
                            "event": [
                                {
                                    "listen": "prerequest",
                                    "script": { "exec": ["console.log('pre');", "// line 2"] }
                                },
                                {
                                    "listen": "test",
                                    "script": { "exec": ["pm.test('ok', () => {});"] }
                                }
                            ]
                        },
                        {
                            "name": "创建用户",
                            "request": {
                                "method": "POST",
                                "header": [
                                    { "key": "Content-Type", "value": "application/json" }
                                ],
                                "body": {
                                    "mode": "raw",
                                    "raw": "{\"name\":\"林知夏\"}",
                                    "options": { "raw": { "language": "json" } }
                                },
                                "url": {
                                    "protocol": "https",
                                    "host": ["api", "example", "com"],
                                    "path": ["v1", "users"],
                                    "query": [
                                        { "key": "dry_run", "value": "true" },
                                        { "key": "off", "value": "1", "disabled": true }
                                    ]
                                },
                                "auth": { "type": "noauth" }
                            }
                        }
                    ]
                },
                {
                    "name": "删除用户",
                    "request": {
                        "method": "DELETE",
                        "url": "https://api.example.com/v1/users/42",
                        "auth": {
                            "type": "apikey",
                            "apikey": [
                                { "key": "key", "value": "X-API-Key" },
                                { "key": "value", "value": "{{api_key}}" },
                                { "key": "in", "value": "query" }
                            ]
                        }
                    }
                }
            ]
        })
    }

    #[test]
    fn parses_collection_info_folders_and_requests_in_order() {
        let c = parse_postman_collection(&sample_collection().to_string()).unwrap();
        assert_eq!(c.name, "用户服务");
        assert_eq!(c.description, "用户相关接口");
        assert_eq!(c.folders, 1);
        assert_eq!(c.requests.len(), 3);
        assert_eq!(c.requests[0].name, "获取用户列表");
        assert_eq!(c.requests[0].folder, vec!["用户"]);
        assert_eq!(c.requests[1].name, "创建用户");
        assert_eq!(c.requests[2].name, "删除用户");
        assert!(c.requests[2].folder.is_empty());
        assert_eq!(c.variables.len(), 1);
        assert_eq!(c.variables[0].key, "base_url");
        assert_eq!(c.requests[0].url, "{{base_url}}/v1/users?page=1");
        assert_eq!(
            c.requests[0].headers,
            vec![("Accept".to_string(), "application/json".to_string())]
        );
        assert!(c.requests[0].follow_redirects);
    }

    #[test]
    fn reconstructs_url_object_and_query_when_raw_is_missing() {
        let c = parse_postman_collection(&sample_collection().to_string()).unwrap();
        assert_eq!(
            c.requests[1].url,
            "https://api.example.com/v1/users?dry_run=true"
        );
    }

    #[test]
    fn resolves_collection_auth_inheritance_and_noauth_override() {
        let c = parse_postman_collection(&sample_collection().to_string()).unwrap();
        assert_eq!(
            c.requests[0].auth,
            Some(PostmanAuth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(c.requests[1].auth, None);
        assert_eq!(
            c.requests[2].auth,
            Some(PostmanAuth::ApiKey {
                key: "X-API-Key".into(),
                value: "{{api_key}}".into(),
                in_query: true
            })
        );
    }

    #[test]
    fn parses_basic_auth_and_unsupported_auth_warning() {
        let doc = json!({
            "info": { "name": "auth", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "basic",
                    "request": {
                        "method": "GET",
                        "url": "https://example.com",
                        "auth": { "type": "basic", "basic": [
                            { "key": "username", "value": "alice" },
                            { "key": "password", "value": "secret" }
                        ]}
                    }
                },
                {
                    "name": "oauth",
                    "request": {
                        "method": "GET",
                        "url": "https://example.com/oauth",
                        "auth": { "type": "oauth2" }
                    }
                }
            ]
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert_eq!(
            c.requests[0].auth,
            Some(PostmanAuth::Basic {
                username: "alice".into(),
                password: "secret".into()
            })
        );
        assert!(matches!(c.requests[1].auth, Some(PostmanAuth::Unsupported { .. })));
        assert!(c.warnings.iter().any(|w| w.contains("oauth2")));
    }

    #[test]
    fn parses_raw_urlencoded_formdata_file_and_graphql_bodies() {
        let doc = json!({
            "info": { "name": "bodies", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "raw xml",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com/raw",
                        "body": { "mode": "raw", "raw": "<a/>", "options": { "raw": { "language": "xml" } } }
                    }
                },
                {
                    "name": "urlencoded",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com/form",
                        "body": { "mode": "urlencoded", "urlencoded": [
                            { "key": "a", "value": "1" },
                            { "key": "b", "value": "2", "disabled": true }
                        ]}
                    }
                },
                {
                    "name": "formdata",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com/upload",
                        "body": { "mode": "formdata", "formdata": [
                            { "key": "title", "value": "hello", "type": "text" },
                            { "key": "avatar", "src": ["C:\\tmp\\a.png"], "type": "file" },
                            { "key": "other", "src": "/tmp/b.txt", "type": "file", "disabled": true }
                        ]}
                    }
                },
                {
                    "name": "file",
                    "request": {
                        "method": "PUT",
                        "url": "https://example.com/blob",
                        "body": { "mode": "file", "file": { "src": "/data/blob.bin" } }
                    }
                },
                {
                    "name": "graphql",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com/graphql",
                        "body": { "mode": "graphql", "graphql": { "query": "{ users { id } }", "variables": "{\"limit\":5}" } }
                    }
                }
            ]
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert_eq!(
            c.requests[0].body,
            PostmanBody::Raw {
                content_type: "application/xml".into(),
                content: "<a/>".into()
            }
        );
        match &c.requests[1].body {
            PostmanBody::UrlEncoded { fields } => {
                assert_eq!(fields.len(), 2);
                assert_eq!(fields[0], PostmanFormField { key: "a".into(), value: "1".into(), is_file: false, enabled: true });
                assert_eq!(fields[1].enabled, false);
            }
            other => panic!("expected urlencoded, got {other:?}"),
        }
        match &c.requests[2].body {
            PostmanBody::FormData { fields } => {
                assert_eq!(fields[0].is_file, false);
                assert_eq!(fields[1], PostmanFormField { key: "avatar".into(), value: "C:\\tmp\\a.png".into(), is_file: true, enabled: true });
                assert_eq!(fields[2].enabled, false);
            }
            other => panic!("expected formdata, got {other:?}"),
        }
        assert_eq!(c.requests[3].body, PostmanBody::File { path: "/data/blob.bin".into() });
        assert_eq!(
            c.requests[4].body,
            PostmanBody::Graphql {
                query: "{ users { id } }".into(),
                variables: "{\"limit\":5}".into()
            }
        );
    }

    #[test]
    fn parses_scripts_events_and_multiple_events_are_merged() {
        let c = parse_postman_collection(&sample_collection().to_string()).unwrap();
        assert_eq!(
            c.requests[0].pre_request_script,
            "console.log('pre');\n// line 2"
        );
        assert_eq!(
            c.requests[0].test_script,
            "pm.test('ok', () => {});"
        );
        assert_eq!(c.requests[1].test_script, "");
    }

    #[test]
    fn parses_collection_level_scripts_from_root_events() {
        let doc = json!({
            "info": {
                "name": "集合脚本",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "event": [
                {
                    "listen": "prerequest",
                    "script": { "exec": ["console.log('root pre');", "// line 2"] }
                },
                {
                    "listen": "test",
                    "script": { "exec": "pm.test('root test', () => {});" }
                },
                {
                    "listen": "test",
                    "disabled": true,
                    "script": { "exec": ["ignored"] }
                }
            ],
            "item": [
                { "name": "x", "request": { "method": "GET", "url": "https://example.com/x" } }
            ]
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert_eq!(c.pre_request_script, "console.log('root pre');\n// line 2");
        assert_eq!(c.test_script, "pm.test('root test', () => {});");
        assert_eq!(c.requests[0].test_script, "");
    }

    #[test]
    fn respects_follow_redirects_behavior_and_missing_url_warning() {
        let doc = json!({
            "info": { "name": "misc", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "no-follow",
                    "protocolProfileBehavior": { "followRedirects": false },
                    "request": { "method": "GET", "url": "https://example.com/a" }
                },
                { "name": "missing-url", "request": { "method": "GET" } },
                { "name": "just-a-string", "request": "https://example.com/str" },
                { "name": "empty-folder", "item": [] }
            ]
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert!(!c.requests[0].follow_redirects);
        assert_eq!(c.requests[1].url, "");
        assert!(c.warnings.iter().any(|w| w.contains("缺少 URL")));
        assert_eq!(c.requests[2].url, "https://example.com/str");
        assert_eq!(c.requests[2].method, "GET");
        assert_eq!(c.folders, 1);
    }

    #[test]
    fn warns_for_unknown_body_mode_and_multiple_files() {
        let doc = json!({
            "info": { "name": "warn", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "weird",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com",
                        "body": { "mode": "graphql" }
                    }
                },
                {
                    "name": "bad-body",
                    "request": {
                        "method": "POST",
                        "url": "https://example.com/bad",
                        "body": { "mode": "binary-v9" }
                    }
                }
            ]
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert!(matches!(c.requests[0].body, PostmanBody::Graphql { .. }));
        assert_eq!(c.requests[1].body, PostmanBody::None);
        assert!(c.warnings.iter().any(|w| w.contains("binary-v9")));
    }

    #[test]
    fn reports_clear_errors_for_invalid_inputs() {
        assert!(parse_postman_collection("{ not json").unwrap_err().contains("JSON 解析失败"));
        assert!(parse_postman_collection("[]").unwrap_err().contains("顶层"));
        assert!(parse_postman_collection("{}").unwrap_err().contains("info"));
        assert!(parse_postman_collection(r#"{"info":{"name":"x"}}"#).unwrap_err().contains("item"));
        let v1 = json!({ "requests": [], "info": {} });
        assert!(parse_postman_collection(&v1.to_string()).unwrap_err().contains("v1"));
        let v1_schema = json!({
            "info": { "name": "old", "schema": "https://schema.getpostman.com/json/collection/v1.0.0/collection.json" },
            "item": []
        });
        assert!(parse_postman_collection(&v1_schema.to_string()).unwrap_err().contains("v1"));
    }

    #[test]
    fn accepts_v2_0_and_warns_on_unknown_schema() {
        let v20 = json!({
            "info": { "name": "legacy", "schema": "https://schema.getpostman.com/json/collection/v2.0.0/collection.json" },
            "item": [{ "name": "ping", "request": { "method": "GET", "url": "https://example.com/ping" } }]
        });
        let c = parse_postman_collection(&v20.to_string()).unwrap();
        assert_eq!(c.requests.len(), 1);
        assert!(c.warnings.is_empty());

        let unknown = json!({
            "info": { "name": "future", "schema": "https://example.com/v9.json" },
            "item": [{ "name": "ping", "request": "https://example.com/ping" }]
        });
        let c = parse_postman_collection(&unknown.to_string()).unwrap();
        assert_eq!(c.requests.len(), 1);
        assert!(c.warnings.iter().any(|w| w.contains("未识别的 Postman schema")));
    }

    #[test]
    fn empty_collection_parses_with_warning() {
        let doc = json!({
            "info": { "name": "空集合", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": []
        });
        let c = parse_postman_collection(&doc.to_string()).unwrap();
        assert!(c.requests.is_empty());
        assert!(c.warnings.iter().any(|w| w.contains("没有可导入的请求")));
    }

    #[test]
    fn export_postman_collection_roundtrips_requests_bodies_auth_and_scripts() {
        let collection = PostmanCollection {
            name: "导出集合".into(),
            description: "用于迁移".into(),
            schema: String::new(),
            folders: 0,
            pre_request_script: "console.log('collection pre');".into(),
            test_script: "tests[\"collection ok\"] = true;".into(),
            variables: vec![PostmanVariable {
                key: "base_url".into(),
                value: "https://api.example.com".into(),
            }],
            auth: None,
            warnings: Vec::new(),
            requests: vec![
                PostmanRequest {
                    name: "raw json".into(),
                    description: "创建用户请求（JSON）".into(),
                    folder: Vec::new(),
                    method: "POST".into(),
                    url: "{{base_url}}/users?x=1".into(),
                    headers: vec![("Accept".into(), "application/json".into())],
                    body: PostmanBody::Raw {
                        content_type: "application/json".into(),
                        content: "{\"a\":1}".into(),
                    },
                    auth: Some(PostmanAuth::Bearer {
                        token: "{{token}}".into(),
                    }),
                    timeout_ms: Some(15_000),
                    follow_redirects: false,
                    pre_request_script: "pm.environment.set('a', 1);".into(),
                    test_script: "pm.test('ok', () => {});".into(),
                    responses: Vec::new(),
                },
                PostmanRequest {
                    name: "form".into(),
                    description: String::new(),
                    folder: vec!["folder".into()],
                    method: "POST".into(),
                    url: "https://example.com/form".into(),
                    headers: Vec::new(),
                    body: PostmanBody::FormData {
                        fields: vec![
                            PostmanFormField {
                                key: "name".into(),
                                value: "林知夏".into(),
                                is_file: false,
                                enabled: true,
                            },
                            PostmanFormField {
                                key: "file".into(),
                                value: "C:\\tmp\\a.txt".into(),
                                is_file: true,
                                enabled: false,
                            },
                        ],
                    },
                    auth: Some(PostmanAuth::ApiKey {
                        key: "X-Key".into(),
                        value: "v".into(),
                        in_query: true,
                    }),
                    timeout_ms: None,
                    follow_redirects: true,
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    responses: Vec::new(),
                },
                PostmanRequest {
                    name: "urlencoded".into(),
                    description: String::new(),
                    folder: Vec::new(),
                    method: "PUT".into(),
                    url: "https://example.com/encoded".into(),
                    headers: Vec::new(),
                    body: PostmanBody::UrlEncoded {
                        fields: vec![PostmanFormField {
                            key: "q".into(),
                            value: "hello world".into(),
                            is_file: false,
                            enabled: true,
                        }],
                    },
                    auth: Some(PostmanAuth::Basic {
                        username: "alice".into(),
                        password: "s3cret".into(),
                    }),
                    timeout_ms: Some(8_000),
                    follow_redirects: true,
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    responses: Vec::new(),
                },
                PostmanRequest {
                    name: "binary".into(),
                    description: String::new(),
                    folder: Vec::new(),
                    method: "POST".into(),
                    url: "https://example.com/upload".into(),
                    headers: Vec::new(),
                    body: PostmanBody::File {
                        path: "C:\\tmp\\blob.bin".into(),
                    },
                    auth: Some(PostmanAuth::NoAuth),
                    timeout_ms: None,
                    follow_redirects: true,
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    responses: Vec::new(),
                },
                PostmanRequest {
                    name: "graphql".into(),
                    description: String::new(),
                    folder: Vec::new(),
                    method: "POST".into(),
                    url: "https://example.com/graphql".into(),
                    headers: Vec::new(),
                    body: PostmanBody::Graphql {
                        query: "{ viewer { id } }".into(),
                        variables: "{\"id\":1}".into(),
                    },
                    auth: None,
                    timeout_ms: None,
                    follow_redirects: true,
                    pre_request_script: String::new(),
                    test_script: String::new(),
                    responses: Vec::new(),
                },
            ],
        };

        let text = export_postman_collection(&collection);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            root["info"]["schema"],
            "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        );
        assert_eq!(root["item"].as_array().unwrap().len(), 5);
        assert_eq!(root["variable"][0]["key"], "base_url");
        assert_eq!(root["item"][0]["description"], "创建用户请求（JSON）");

        let parsed = parse_postman_collection(&text).unwrap();
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
        assert_eq!(parsed.name, "导出集合");
        assert_eq!(parsed.description, "用于迁移");
        assert_eq!(parsed.pre_request_script, collection.pre_request_script);
        assert_eq!(parsed.test_script, collection.test_script);
        assert_eq!(parsed.variables, collection.variables);
        assert_eq!(parsed.requests.len(), 5);

        let raw = &parsed.requests[0];
        assert_eq!(raw.name, "raw json");
        assert_eq!(raw.description, "创建用户请求（JSON）");
        assert_eq!(parsed.requests[1].description, "");
        assert_eq!(raw.url, "{{base_url}}/users?x=1");
        assert_eq!(raw.headers, vec![("Accept".to_string(), "application/json".to_string())]);
        assert_eq!(
            raw.body,
            PostmanBody::Raw {
                content_type: "application/json".into(),
                content: "{\"a\":1}".into()
            }
        );
        assert_eq!(
            raw.auth,
            Some(PostmanAuth::Bearer {
                token: "{{token}}".into()
            })
        );
        assert_eq!(raw.timeout_ms, Some(15_000));
        assert!(!raw.follow_redirects);
        assert_eq!(raw.pre_request_script, "pm.environment.set('a', 1);");
        assert_eq!(raw.test_script, "pm.test('ok', () => {});");

        let form = &parsed.requests[1];
        assert_eq!(form.name, "folder / form");
        assert!(form.folder.is_empty());
        assert_eq!(
            form.body,
            PostmanBody::FormData {
                fields: vec![
                    PostmanFormField {
                        key: "name".into(),
                        value: "林知夏".into(),
                        is_file: false,
                        enabled: true
                    },
                    PostmanFormField {
                        key: "file".into(),
                        value: "C:\\tmp\\a.txt".into(),
                        is_file: true,
                        enabled: false
                    }
                ]
            }
        );
        assert_eq!(
            form.auth,
            Some(PostmanAuth::ApiKey {
                key: "X-Key".into(),
                value: "v".into(),
                in_query: true
            })
        );

        let encoded = &parsed.requests[2];
        assert_eq!(
            encoded.auth,
            Some(PostmanAuth::Basic {
                username: "alice".into(),
                password: "s3cret".into()
            })
        );
        assert_eq!(encoded.timeout_ms, Some(8_000));
        assert_eq!(
            encoded.body,
            PostmanBody::UrlEncoded {
                fields: vec![PostmanFormField {
                    key: "q".into(),
                    value: "hello world".into(),
                    is_file: false,
                    enabled: true
                }]
            }
        );

        assert_eq!(
            parsed.requests[3].body,
            PostmanBody::File {
                path: "C:\\tmp\\blob.bin".into()
            }
        );
        // Explicit `noauth` parses back as "no auth" (inherited-less).
        assert_eq!(parsed.requests[3].auth, None);
        assert_eq!(parsed.requests[4].body, collection.requests[4].body);
    }

    #[test]
    fn postman_responses_parse_export_and_roundtrip() {
        let json = serde_json::json!({
            "info": {
                "name": "响应示例",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "item": [{
                "name": "Get user",
                "request": { "method": "GET", "url": "https://api.example.com/user" },
                "response": [
                    {
                        "name": "成功",
                        "status": "OK",
                        "code": 200,
                        "header": [
                            { "key": "Content-Type", "value": "application/json", "type": "text" }
                        ],
                        "body": "{\"id\":1}",
                        "responseTime": 123
                    },
                    {
                        "name": "失败",
                        "status": "Not Found",
                        "code": 404,
                        "header": [],
                        "body": "not found"
                    }
                ]
            }]
        })
        .to_string();
        let collection = parse_postman_collection(&json).unwrap();
        let request = &collection.requests[0];
        assert_eq!(request.responses.len(), 2);
        assert_eq!(request.responses[0].name, "成功");
        assert_eq!(request.responses[0].status, 200);
        assert_eq!(request.responses[0].status_text, "OK");
        assert_eq!(request.responses[0].body, "{\"id\":1}");
        assert_eq!(request.responses[0].elapsed_ms, Some(123));
        assert_eq!(request.responses[1].status, 404);
        assert_eq!(request.responses[1].status_text, "Not Found");
        assert_eq!(request.responses[1].elapsed_ms, None);

        let exported = export_postman_collection(&collection);
        let root: Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(root["item"][0]["response"][0]["code"], 200);
        assert_eq!(root["item"][0]["response"][0]["body"], "{\"id\":1}");
        assert_eq!(root["item"][0]["response"][0]["responseTime"], 123);
        let reparsed = parse_postman_collection(&exported).unwrap();
        assert_eq!(reparsed.requests[0].responses, request.responses);
    }

    #[test]
    fn postman_request_description_accepts_string_and_object_forms() {
        let source = r#"{
            "info": { "name": "描述导入", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [
                {
                    "name": "字符串描述",
                    "description": "普通描述文本",
                    "request": { "method": "GET", "url": "https://example.com/a" }
                },
                {
                    "name": "对象描述",
                    "description": { "content": "**Markdown** 描述", "type": "text/markdown" },
                    "request": { "method": "POST", "url": "https://example.com/b" }
                },
                {
                    "name": "请求内描述",
                    "request": {
                        "method": "GET",
                        "url": "https://example.com/c",
                        "description": "兼容请求对象上的 description"
                    }
                }
            ]
        }"#;
        let parsed = parse_postman_collection(source).unwrap();
        assert_eq!(parsed.requests.len(), 3);
        assert_eq!(parsed.requests[0].description, "普通描述文本");
        assert_eq!(parsed.requests[1].description, "**Markdown** 描述");
        assert_eq!(parsed.requests[2].description, "兼容请求对象上的 description");
        let exported = export_postman_collection(&parsed);
        let root: Value = serde_json::from_str(&exported).unwrap();
        assert_eq!(root["item"][1]["description"], "**Markdown** 描述");
        let reparsed = parse_postman_collection(&exported).unwrap();
        assert_eq!(reparsed.requests[1].description, "**Markdown** 描述");
    }

    #[test]
    fn export_postman_collection_writes_collection_auth_and_roundtrips_inherited_requests() {
        let collection = PostmanCollection {
            name: "带集合授权".into(),
            description: "共享 Bearer".into(),
            auth: Some(PostmanAuth::Bearer {
                token: "{{token}}".into(),
            }),
            variables: vec![PostmanVariable {
                key: "token".into(),
                value: "tpl".into(),
            }],
            requests: vec![PostmanRequest {
                name: "继承授权".into(),
                method: "GET".into(),
                url: "https://example.com/me".into(),
                auth: None,
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = export_postman_collection(&collection);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["auth"]["type"], "bearer");
        assert_eq!(root["auth"]["bearer"][0]["key"], "token");
        assert!(root["item"][0]["request"].get("auth").is_none());

        let parsed = parse_postman_collection(&text).unwrap();
        assert_eq!(parsed.auth, collection.auth);
        assert_eq!(parsed.requests[0].auth, collection.auth);
    }
}
