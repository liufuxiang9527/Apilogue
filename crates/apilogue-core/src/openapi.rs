//! OpenAPI 3.x / Swagger 2.0 import (IO-07).
//!
//! Accepts JSON or YAML documents and converts every HTTP operation into a
//! flattened [`PostmanCollection`] so the existing import preview / confirm
//! workflow can be reused unchanged:
//!
//! - first `servers[0].url` (OpenAPI 3) or `scheme://host/basePath` (Swagger 2)
//!   becomes the collection variable `base_url`;
//! - tags become one-level folders;
//! - path / query / header parameters become `{{parameter}}` placeholders and
//!   matching collection variables (example / default / enum / empty);
//! - JSON request bodies are generated from schema examples / types (with local
//!   `$ref` resolution), multipart form-data and urlencoded bodies become
//!   structured form fields;
//! - the first 2xx response (or first status code) generates a simple status
//!   code test script.

use crate::postman::{
    PostmanAuth, PostmanBody, PostmanCollection, PostmanFormField, PostmanRequest,
    PostmanVariable,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HTTP_METHODS: [&str; 7] = ["get", "post", "put", "patch", "delete", "head", "options"];

fn parse_openapi_value(trimmed: &str) -> Result<Value, String> {
    if trimmed.is_empty() {
        return Err("文件内容为空".into());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        match serde_json::from_str(trimmed) {
            Ok(v) => Ok(v),
            Err(json_err) => serde_yaml::from_str(trimmed).map_err(|yaml_err| {
                format!("解析 JSON/YAML 失败：JSON: {json_err}；YAML: {yaml_err}")
            }),
        }
    } else {
        serde_yaml::from_str(trimmed).map_err(|e| format!("解析 YAML 失败：{e}"))
    }
}

fn lookup_ref_value<'a>(doc: &'a Value, reference: &str) -> Option<&'a Value> {
    if reference.is_empty() || reference == "#" {
        return Some(doc);
    }
    resolve_pointer(doc, reference)
}

fn inline_external_refs_value(
    value: &Value,
    doc_root: &Value,
    doc_file: &Path,
    is_root_doc: bool,
    cache: &mut BTreeMap<PathBuf, Value>,
    stack: &mut Vec<String>,
    depth: usize,
) -> Value {
    if depth > 48 {
        return value.clone();
    }
    if let Some(obj) = value.as_object() {
        if let Some(reference) = obj.get("$ref").and_then(Value::as_str) {
            let reference = reference.trim();
            if reference.starts_with("#/") || reference == "#" {
                let key = format!("{}#{}", doc_file.display(), reference);
                if stack.iter().any(|existing| existing == &key) {
                    return if is_root_doc {
                        value.clone()
                    } else {
                        Value::Object(Map::new())
                    };
                }
                if let Some(target) = lookup_ref_value(doc_root, reference) {
                    stack.push(key);
                    let resolved = inline_external_refs_value(
                        target,
                        doc_root,
                        doc_file,
                        is_root_doc,
                        cache,
                        stack,
                        depth + 1,
                    );
                    stack.pop();
                    return resolved;
                }
                return value.clone();
            }
            let lower = reference.to_ascii_lowercase();
            if lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("data:")
            {
                return value.clone();
            }
            let (file_part, fragment) = match reference.split_once('#') {
                Some((file, frag)) => (file, format!("#{frag}")),
                None => (reference, String::new()),
            };
            let raw_path = Path::new(file_part);
            let candidate = if raw_path.is_absolute() {
                raw_path.to_path_buf()
            } else {
                doc_file
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(raw_path)
            };
            let canonical = std::fs::canonicalize(&candidate).unwrap_or(candidate);
            let key = format!("{}#{}", canonical.display(), fragment);
            if stack.iter().any(|existing| existing == &key) {
                return Value::Object(Map::new());
            }
            let external_doc = if let Some(cached) = cache.get(&canonical) {
                cached.clone()
            } else {
                let Ok(content) = std::fs::read_to_string(&canonical) else {
                    // Leave the original `$ref` so the parser reports a warning.
                    return value.clone();
                };
                let Ok(parsed) = parse_openapi_value(content.trim()) else {
                    return value.clone();
                };
                cache.insert(canonical.clone(), parsed.clone());
                parsed
            };
            let target = if fragment.is_empty() || fragment == "#" {
                Some(&external_doc)
            } else {
                lookup_ref_value(&external_doc, &fragment)
            };
            let Some(target) = target else {
                return value.clone();
            };
            stack.push(key);
            let resolved = inline_external_refs_value(
                target,
                &external_doc,
                &canonical,
                false,
                cache,
                stack,
                depth + 1,
            );
            stack.pop();
            return resolved;
        }
    }
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| {
                    inline_external_refs_value(
                        item, doc_root, doc_file, is_root_doc, cache, stack, depth,
                    )
                })
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, item) in map {
                out.insert(
                    key.clone(),
                    inline_external_refs_value(
                        item, doc_root, doc_file, is_root_doc, cache, stack, depth,
                    ),
                );
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// IO-07: inline external file `$ref` values relative to `base_dir` (JSON or
/// YAML fragments such as `schemas.yaml#/components/schemas/User`). Local
/// `#/...` refs inside external files are resolved against their own document;
/// HTTP(S) refs and unreadable files are left untouched so the regular parser
/// can emit warnings; cyclic external refs become empty objects.
pub fn resolve_openapi_external_refs(text: &str, base_dir: &Path) -> Result<String, String> {
    let value = parse_openapi_value(text.trim())?;
    let root_file = base_dir.join("__root_openapi__");
    let mut cache = BTreeMap::new();
    let mut stack = Vec::new();
    let resolved = inline_external_refs_value(
        &value, &value, &root_file, true, &mut cache, &mut stack, 0,
    );
    serde_json::to_string(&resolved)
        .map_err(|err| format!("序列化解析后的 OpenAPI 文档失败：{err}"))
}

/// Parse an OpenAPI 3.x or Swagger 2.0 document (YAML or JSON).
pub fn parse_openapi_document(text: &str) -> Result<PostmanCollection, String> {
    let trimmed = text.trim();
    let value = parse_openapi_value(trimmed)?;
    let Some(root) = value.as_object() else {
        return Err("不是有效的 OpenAPI / Swagger 文档：顶层应为对象".into());
    };

    let is_swagger2 = if let Some(version) = root.get("openapi").and_then(Value::as_str) {
        let v = version.trim();
        if !v.starts_with('3') {
            return Err(format!(
                "不支持的 OpenAPI 版本 `{v}`：仅支持 OpenAPI 3.x 与 Swagger 2.0"
            ));
        }
        false
    } else if let Some(version) = root.get("swagger").and_then(Value::as_str) {
        let v = version.trim();
        if v != "2.0" {
            return Err(format!(
                "不支持的 Swagger 版本 `{v}`：仅支持 Swagger 2.0 与 OpenAPI 3.x"
            ));
        }
        true
    } else {
        return Err(
            "不是有效的 OpenAPI / Swagger 文档：缺少 `openapi` 或 `swagger` 字段".into(),
        );
    };
    let spec_label = if is_swagger2 {
        "Swagger 2.0".to_string()
    } else {
        format!(
            "OpenAPI {}",
            root.get("openapi").and_then(Value::as_str).unwrap_or("3")
        )
    };

    let info = root.get("info").and_then(Value::as_object);
    let name = info
        .and_then(|i| i.get("title"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("OpenAPI 导入")
        .to_string();
    let mut description = info
        .and_then(|i| i.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if let Some(version) = info
        .and_then(|i| i.get("version"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !description.is_empty() {
            description.push_str("\n\n");
        }
        description.push_str(&format!("{spec_label} · API {version}"));
    }

    let mut warnings: Vec<String> = Vec::new();
    let servers = collect_servers(root, is_swagger2);
    let base_url = servers.first().cloned().unwrap_or_default();
    if servers.len() > 1 {
        warnings.push(format!(
            "检测到 {} 个服务器地址，仅使用第一个：{}",
            servers.len(),
            base_url
        ));
    }
    if base_url.is_empty() {
        warnings.push("未定义服务器地址，`base_url` 变量留空，请导入后手动补填".into());
    }

    let mut variables: Vec<PostmanVariable> = vec![PostmanVariable {
        key: "base_url".into(),
        value: base_url.trim_end_matches('/').to_string(),
    }];

    // Security schemes (OpenAPI 3 `components.securitySchemes` / Swagger 2
    // `securityDefinitions`): map the first supported requirement to auth.
    let schemes: Map<String, Value> = if is_swagger2 {
        root.get("securityDefinitions")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    } else {
        value
            .pointer("/components/securitySchemes")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let root_security = root.get("security").and_then(Value::as_array).cloned();
    let mut warned_security: BTreeSet<String> = BTreeSet::new();
    let collection_auth: Option<PostmanAuth> = root_security
        .as_ref()
        .filter(|reqs| !reqs.is_empty())
        .and_then(|reqs| {
            map_security_requirements(
                reqs,
                &schemes,
                &mut variables,
                &mut warnings,
                &mut warned_security,
            )
        });

    let Some(paths) = root.get("paths").and_then(Value::as_object) else {
        return Err("不是有效的 OpenAPI / Swagger 文档：缺少 `paths` 对象".into());
    };
    if paths.is_empty() {
        warnings.push("`paths` 为空，没有可导入的接口".into());
    }

    let mut requests: Vec<PostmanRequest> = Vec::new();
    let mut tag_names: BTreeSet<String> = BTreeSet::new();

    for (path, item) in paths {
        if path.starts_with("x-") {
            continue;
        }
        let Some(path_obj) = item.as_object() else {
            warnings.push(format!("路径 `{path}` 格式无效，已跳过"));
            continue;
        };
        let path_params: Vec<Value> = path_obj
            .get("parameters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for method in HTTP_METHODS {
            let Some(op_val) = path_obj.get(method) else {
                continue;
            };
            let Some(op) = op_val.as_object() else {
                warnings.push(format!(
                    "操作 {} {path} 格式无效，已跳过",
                    method.to_uppercase()
                ));
                continue;
            };
            let request = build_request(
                &value,
                &value,
                path,
                method,
                op,
                &path_params,
                is_swagger2,
                &schemes,
                collection_auth.as_ref(),
                &mut variables,
                &mut tag_names,
                &mut warnings,
                &mut warned_security,
            );
            requests.push(request);
        }
    }

    Ok(PostmanCollection {
        name,
        description,
        schema: spec_label,
        folders: tag_names.len(),
        pre_request_script: String::new(),
        test_script: String::new(),
        requests,
        variables,
        auth: collection_auth,
        warnings,
    })
}

fn collect_servers(root: &Map<String, Value>, is_swagger2: bool) -> Vec<String> {
    if is_swagger2 {
        let host = root
            .get("host")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if host.is_empty() {
            return Vec::new();
        }
        let scheme = root
            .get("schemes")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().filter_map(Value::as_str).next())
            .unwrap_or("https");
        let base_path = root
            .get("basePath")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let base_path = if base_path.is_empty() || base_path.starts_with('/') {
            base_path.to_string()
        } else {
            format!("/{base_path}")
        };
        return vec![format!("{scheme}://{host}{base_path}")];
    }
    let mut servers = Vec::new();
    if let Some(items) = root.get("servers").and_then(Value::as_array) {
        for server in items {
            let Some(url) = server.get("url").and_then(Value::as_str) else {
                continue;
            };
            let mut resolved = url.trim().to_string();
            if let Some(vars) = server.get("variables").and_then(Value::as_object) {
                for (key, def) in vars {
                    if let Some(default) = def.get("default") {
                        resolved = resolved.replace(
                            &format!("{{{key}}}"),
                            &scalar_to_string(default),
                        );
                    }
                }
            }
            if !resolved.is_empty() {
                servers.push(resolved);
            }
        }
    }
    servers
}

fn scalar_to_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn add_variable(variables: &mut Vec<PostmanVariable>, key: &str, value: String) {
    if key.trim().is_empty() {
        return;
    }
    if let Some(existing) = variables.iter_mut().find(|v| v.key == key) {
        if existing.value.is_empty() && !value.is_empty() {
            existing.value = value;
        }
    } else {
        variables.push(PostmanVariable {
            key: key.to_string(),
            value,
        });
    }
}

fn resolve_pointer<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    if !reference.starts_with("#/") {
        return None;
    }
    let mut current = root;
    for raw in reference.trim_start_matches("#/").split('/') {
        let token = raw.replace("~1", "/").replace("~0", "~");
        current = current.get(&token)?;
    }
    Some(current)
}

fn resolve_object(root: &Value, value: &Value, warnings: &mut Vec<String>) -> Option<Map<String, Value>> {
    let mut current = value.clone();
    let mut depth = 0;
    while let Some(reference) = current.get("$ref").and_then(Value::as_str) {
        if depth >= 8 {
            warnings.push(format!("`$ref` 嵌套过深，已跳过：{reference}"));
            return None;
        }
        let Some(target) = resolve_pointer(root, reference) else {
            warnings.push(format!("无法解析 `$ref`：{reference}"));
            return None;
        };
        current = target.clone();
        depth += 1;
    }
    current.as_object().cloned()
}

fn resolve_ref_value(root: &Value, value: &Value, warnings: &mut Vec<String>) -> Value {
    let mut current = value.clone();
    let mut depth = 0;
    while let Some(reference) = current.get("$ref").and_then(Value::as_str) {
        if depth >= 8 {
            warnings.push(format!("`$ref` 嵌套过深，已停止解析：{reference}"));
            return current;
        }
        let Some(target) = resolve_pointer(root, reference) else {
            warnings.push(format!("无法解析 `$ref`：{reference}"));
            return current;
        };
        current = target.clone();
        depth += 1;
    }
    current
}

fn placeholder(name: &str) -> String {
    format!("{{{{{name}}}}}")
}

fn param_variable_value(
    root: &Value,
    param: &Map<String, Value>,
    is_swagger2: bool,
    warnings: &mut Vec<String>,
) -> String {
    if let Some(v) = param.get("example") {
        return scalar_to_string(v);
    }
    if is_swagger2 {
        if let Some(v) = param.get("default").or_else(|| param.get("x-example")) {
            return scalar_to_string(v);
        }
        if let Some(v) = param.get("enum").and_then(Value::as_array).and_then(|a| a.first()) {
            return scalar_to_string(v);
        }
        return String::new();
    }
    let Some(schema_val) = param.get("schema") else {
        return String::new();
    };
    let schema = resolve_ref_value(root, schema_val, warnings);
    if let Some(v) = schema.get("example").or_else(|| schema.get("default")) {
        return scalar_to_string(v);
    }
    if let Some(v) = schema.get("enum").and_then(Value::as_array).and_then(|a| a.first()) {
        return scalar_to_string(v);
    }
    for (key, example) in param
        .get("examples")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if let Some(v) = example.get("value") {
            return scalar_to_string(v);
        }
        let _ = key;
    }
    String::new()
}

fn generate_example(
    root: &Value,
    schema: &Value,
    warnings: &mut Vec<String>,
    depth: usize,
) -> Value {
    if depth > 10 {
        warnings.push("schema 嵌套层级过深，示例值已截断".into());
        return Value::Null;
    }
    let Some(obj) = schema.as_object() else {
        return Value::String(String::new());
    };
    if let Some(reference) = obj.get("$ref").and_then(Value::as_str) {
        let resolved = resolve_ref_value(root, schema, warnings);
        if resolved.get("$ref").is_some() {
            return Value::String(String::new());
        }
        let _ = reference;
        return generate_example(root, &resolved, warnings, depth + 1);
    }
    if let Some(example) = obj.get("example") {
        return example.clone();
    }
    if let Some(default) = obj.get("default") {
        return default.clone();
    }
    if let Some(first) = obj.get("enum").and_then(Value::as_array).and_then(|a| a.first()) {
        return first.clone();
    }
    if let Some(all_of) = obj.get("allOf").and_then(Value::as_array) {
        let mut merged = Map::new();
        let mut all_objects = true;
        for part in all_of {
            let sample = generate_example(root, part, warnings, depth + 1);
            match sample {
                Value::Object(map) => {
                    for (k, v) in map {
                        merged.insert(k, v);
                    }
                }
                other => {
                    all_objects = false;
                    if all_of.len() == 1 {
                        return other;
                    }
                }
            }
        }
        if all_objects || !merged.is_empty() {
            return Value::Object(merged);
        }
    }
    for key in ["oneOf", "anyOf"] {
        if let Some(first) = obj.get(key).and_then(Value::as_array).and_then(|a| a.first()) {
            return generate_example(root, first, warnings, depth + 1);
        }
    }
    let schema_type = match obj.get("type") {
        Some(Value::String(s)) => s.as_str(),
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or(""),
        _ => {
            if obj.contains_key("properties") {
                "object"
            } else if obj.contains_key("items") {
                "array"
            } else {
                "string"
            }
        }
    };
    match schema_type {
        "object" => {
            let mut map = Map::new();
            if let Some(props) = obj.get("properties").and_then(Value::as_object) {
                for (key, prop) in props {
                    map.insert(key.clone(), generate_example(root, prop, warnings, depth + 1));
                }
            }
            Value::Object(map)
        }
        "array" => {
            if let Some(items) = obj.get("items") {
                vec![generate_example(root, items, warnings, depth + 1)].into()
            } else {
                Vec::<Value>::new().into()
            }
        }
        "integer" | "number" => json!(0),
        "boolean" => json!(true),
        "string" => {
            let format = obj.get("format").and_then(Value::as_str).unwrap_or("");
            let text = match format {
                "date-time" => "2026-01-01T00:00:00Z",
                "date" => "2026-01-01",
                "email" => "user@example.com",
                "uuid" => "00000000-0000-4000-8000-000000000000",
                "uri" | "url" => "https://example.com",
                _ => "",
            };
            json!(text)
        }
        _ => Value::Null,
    }
}

fn collect_parameters(
    root: &Value,
    path_params: &[Value],
    op_params: Option<&Vec<Value>>,
    warnings: &mut Vec<String>,
) -> Vec<Map<String, Value>> {
    let mut result: Vec<Map<String, Value>> = Vec::new();
    for raw in path_params.iter().chain(op_params.into_iter().flatten()) {
        let Some(param) = resolve_object(root, raw, warnings) else {
            continue;
        };
        let name = param
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let location = param
            .get("in")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(existing) = result
            .iter_mut()
            .find(|p| p.get("name").and_then(Value::as_str) == Some(name.as_str()) && p.get("in").and_then(Value::as_str) == Some(location.as_str()))
        {
            *existing = param;
        } else {
            result.push(param);
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn build_request(
    root: &Value,
    root_value: &Value,
    path: &str,
    method: &str,
    op: &Map<String, Value>,
    path_params: &[Value],
    is_swagger2: bool,
    schemes: &Map<String, Value>,
    collection_auth: Option<&PostmanAuth>,
    variables: &mut Vec<PostmanVariable>,
    tag_names: &mut BTreeSet<String>,
    warnings: &mut Vec<String>,
    warned_security: &mut BTreeSet<String>,
) -> PostmanRequest {
    let method_upper = method.to_uppercase();
    let op_id = op.get("operationId").and_then(Value::as_str).unwrap_or("");
    let summary = op.get("summary").and_then(Value::as_str).unwrap_or("");
    let name = if !summary.trim().is_empty() {
        summary.trim().to_string()
    } else if !op_id.trim().is_empty() {
        op_id.trim().to_string()
    } else {
        format!("{method_upper} {path}")
    };
    let tag = op
        .get("tags")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().filter_map(Value::as_str).next())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    let folder = if let Some(tag) = &tag {
        tag_names.insert(tag.clone());
        vec![tag.clone()]
    } else {
        Vec::new()
    };

    let op_params = op.get("parameters").and_then(Value::as_array).cloned();
    let params = collect_parameters(root, path_params, op_params.as_ref(), warnings);

    let mut resolved_path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };
    let mut query_parts: Vec<String> = Vec::new();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut form_data_params: Vec<&Map<String, Value>> = Vec::new();
    let mut swagger_body_param: Option<&Map<String, Value>> = None;

    for param in &params {
        let location = param.get("in").and_then(Value::as_str).unwrap_or("");
        if location == "body" {
            swagger_body_param = Some(param);
            continue;
        }
        if location == "formData" {
            form_data_params.push(param);
            continue;
        }
        let name = param.get("name").and_then(Value::as_str).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let sample = param_variable_value(root_value, param, is_swagger2, warnings);
        match location {
            "path" => {
                resolved_path = resolved_path.replace(&format!("{{{name}}}"), &placeholder(name));
                add_variable(variables, name, sample);
            }
            "query" => {
                query_parts.push(format!("{name}={}", placeholder(name)));
                add_variable(variables, name, sample);
            }
            "header" => {
                headers.push((name.to_string(), placeholder(name)));
                add_variable(variables, name, sample);
            }
            _ => {}
        }
    }

    // Warn about unresolved `{param}` placeholders left in the path.
    let mut unresolved: Vec<String> = Vec::new();
    let mut rest = resolved_path.as_str();
    while let Some(start) = rest.find('{') {
        if rest[start..].starts_with("{{") {
            rest = &rest[start + 2..];
            continue;
        }
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else { break; };
        let inner = &after[..end];
        if !inner.is_empty() && !unresolved.iter().any(|u| u == inner) {
            unresolved.push(inner.to_string());
        }
        rest = &after[end + 1..];
    }
    if !unresolved.is_empty() {
        warnings.push(format!(
            "操作 {method_upper} {path} 的路径参数未在 parameters 中定义：{}",
            unresolved
                .iter()
                .map(|n| format!("{{{n}}}"))
                .collect::<Vec<_>>()
                .join("、")
        ));
    }

    if !query_parts.is_empty() {
        resolved_path.push('?');
        resolved_path.push_str(&query_parts.join("&"));
    }
    let url = format!("{}{}", placeholder("base_url"), resolved_path);

    let consumes: Vec<String> = op
        .get("consumes")
        .and_then(Value::as_array)
        .or_else(|| root.get("consumes").and_then(Value::as_array))
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();

    let mut body = PostmanBody::None;
    if is_swagger2 {
        if !form_data_params.is_empty() {
            let has_file = form_data_params.iter().any(|p| {
                p.get("type").and_then(Value::as_str) == Some("file")
            });
            let is_urlencoded = !has_file
                && consumes
                    .iter()
                    .any(|c| c.starts_with("application/x-www-form-urlencoded"));
            let mut fields: Vec<PostmanFormField> = Vec::new();
            for param in &form_data_params {
                let key = param.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                if key.trim().is_empty() {
                    continue;
                }
                let is_file = param.get("type").and_then(Value::as_str) == Some("file");
                let value = if is_file {
                    param_variable_value(root_value, param, true, warnings)
                } else {
                    let sample =
                        generate_example(root_value, &Value::Object((*param).clone()), warnings, 0);
                    let text = match sample {
                        Value::String(s) => s,
                        Value::Null => param_variable_value(root_value, param, true, warnings),
                        other => other.to_string(),
                    };
                    if text.is_empty() {
                        placeholder(&key)
                    } else {
                        text
                    }
                };
                fields.push(PostmanFormField {
                    key,
                    value,
                    is_file,
                    enabled: true,
                });
            }
            body = if is_urlencoded {
                PostmanBody::UrlEncoded { fields }
            } else {
                PostmanBody::FormData { fields }
            };
        } else if let Some(param) = swagger_body_param {
            let schema = param.get("schema").cloned().unwrap_or(json!({}));
            let example = generate_example(root_value, &schema, warnings, 0);
            let content_type = consumes
                .iter()
                .find(|c| c.to_ascii_lowercase().contains("graphql"))
                .or_else(|| consumes.iter().find(|c| c.contains("json")))
                .cloned()
                .or_else(|| consumes.first().cloned())
                .unwrap_or_else(|| "application/json".to_string());
            let graphql_media = content_type.to_ascii_lowercase().contains("graphql");
            if let Some(graphql) =
                graphql_body_from_value(&example, graphql_media, &content_type, warnings)
            {
                body = graphql;
            } else {
                let content = if content_type.contains("json") {
                    serde_json::to_string_pretty(&example).unwrap_or_else(|_| "{}".into())
                } else {
                    match example {
                        Value::String(s) => s,
                        other => other.to_string(),
                    }
                };
                body = PostmanBody::Raw {
                    content_type,
                    content,
                };
            }
        }
    } else if let Some(request_body) = op.get("requestBody") {
        if let Some(rb) = resolve_object(root_value, request_body, warnings) {
            if let Some(content) = rb.get("content").and_then(Value::as_object) {
                let chosen = content
                    .iter()
                    .find(|(k, _)| {
                        let lower = k.to_ascii_lowercase();
                        lower.starts_with("application/graphql") && !lower.contains("json")
                    })
                    .or_else(|| {
                        content
                            .iter()
                            .find(|(k, _)| k.eq_ignore_ascii_case("application/json"))
                    })
                    .or_else(|| {
                        content
                            .iter()
                            .find(|(k, _)| k.to_ascii_lowercase().contains("json"))
                    })
                    .or_else(|| content.iter().next());
                if let Some((media_type, media)) = chosen {
                    let mt_lower = media_type.to_ascii_lowercase();
                    let schema = media.get("schema");
                    if let Some(graphql) =
                        graphql_body_from_media(root_value, media_type, media, warnings)
                    {
                        body = graphql;
                    } else if mt_lower.starts_with("multipart/form-data") {
                        let fields = form_fields_from_schema(
                            root_value,
                            schema,
                            true,
                            variables,
                            warnings,
                        );
                        if !fields.is_empty() {
                            body = PostmanBody::FormData { fields };
                        }
                    } else if mt_lower.starts_with("application/x-www-form-urlencoded") {
                        let fields = form_fields_from_schema(
                            root_value,
                            schema,
                            false,
                            variables,
                            warnings,
                        );
                        if !fields.is_empty() {
                            body = PostmanBody::UrlEncoded { fields };
                        }
                    } else {
                        let example = media
                            .get("example")
                            .cloned()
                            .or_else(|| {
                                media
                                    .get("examples")
                                    .and_then(Value::as_object)
                                    .and_then(|m| m.values().next())
                                    .and_then(|e| e.get("value"))
                                    .cloned()
                            })
                            .or_else(|| {
                                schema.map(|s| generate_example(root_value, s, warnings, 0))
                            })
                            .unwrap_or(Value::Null);
                        let content = if media_type.contains("json") {
                            serde_json::to_string_pretty(&example)
                                .unwrap_or_else(|_| "{}".into())
                        } else {
                            match example {
                                Value::String(s) => s,
                                other => other.to_string(),
                            }
                        };
                        body = PostmanBody::Raw {
                            content_type: media_type.clone(),
                            content,
                        };
                    }
                }
            }
        }
    }

    let test_script = response_test_script(op);

    // Operation-level `security` overrides the root requirement; `security: []`
    // explicitly disables auth for this operation.
    let auth = if let Some(op_security) = op.get("security").and_then(Value::as_array) {
        if op_security.is_empty() {
            Some(PostmanAuth::NoAuth)
        } else {
            map_security_requirements(
                op_security,
                schemes,
                variables,
                warnings,
                warned_security,
            )
        }
    } else {
        collection_auth.cloned()
    };

    PostmanRequest {
        name,
        description: String::new(),
        folder,
        method: method_upper,
        url,
        headers,
        body,
        auth,
        timeout_ms: None,
        follow_redirects: true,
        pre_request_script: String::new(),
        test_script,
        responses: Vec::new(),
    }
}

/// Variable name derived from an API key header / query name, e.g.
/// `X-API-Key` -> `x_api_key`.
fn security_variable_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_underscore = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_underscore = false;
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_').to_string();
    if trimmed.is_empty() {
        "api_key".to_string()
    } else if trimmed.as_bytes()[0].is_ascii_digit() {
        format!("key_{trimmed}")
    } else {
        trimmed
    }
}

fn basic_auth_mapping(variables: &mut Vec<PostmanVariable>) -> PostmanAuth {
    add_variable(variables, "basic_username", String::new());
    add_variable(variables, "basic_password", String::new());
    PostmanAuth::Basic {
        username: "{{basic_username}}".into(),
        password: "{{basic_password}}".into(),
    }
}

fn warn_unsupported_security(
    warned: &mut BTreeSet<String>,
    warnings: &mut Vec<String>,
    scheme_name: &str,
    reason: &str,
) {
    if warned.insert(format!("unsupported:{scheme_name}")) {
        warnings.push(format!(
            "安全方案 `{scheme_name}` {reason}，未自动映射为授权配置"
        ));
    }
}

fn map_security_scheme(
    scheme_name: &str,
    scheme: &Value,
    variables: &mut Vec<PostmanVariable>,
    warnings: &mut Vec<String>,
    warned: &mut BTreeSet<String>,
) -> Option<PostmanAuth> {
    let Some(obj) = scheme.as_object() else {
        warn_unsupported_security(warned, warnings, scheme_name, "格式无效");
        return None;
    };
    let kind = obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match kind.as_str() {
        "apikey" => {
            let name = obj.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let location = obj
                .get("in")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if name.is_empty() || !matches!(location.as_str(), "header" | "query") {
                warn_unsupported_security(
                    warned,
                    warnings,
                    scheme_name,
                    "缺少有效的 name / in（仅支持 header 或 query）",
                );
                return None;
            }
            let var = security_variable_name(name);
            add_variable(variables, &var, String::new());
            Some(PostmanAuth::ApiKey {
                key: name.to_string(),
                value: placeholder(&var),
                in_query: location == "query",
            })
        }
        "http" => {
            let http_scheme = obj
                .get("scheme")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            match http_scheme.as_str() {
                "bearer" => {
                    add_variable(variables, "bearer_token", String::new());
                    Some(PostmanAuth::Bearer {
                        token: "{{bearer_token}}".into(),
                    })
                }
                "basic" => Some(basic_auth_mapping(variables)),
                other => {
                    let label = if other.is_empty() { "?" } else { other };
                    warn_unsupported_security(
                        warned,
                        warnings,
                        scheme_name,
                        &format!("类型为 HTTP `{label}`（仅支持 bearer / basic）"),
                    );
                    None
                }
            }
        }
        "basic" => Some(basic_auth_mapping(variables)),
        "oauth2" => {
            warn_unsupported_security(warned, warnings, scheme_name, "类型为 OAuth2");
            None
        }
        "openidconnect" => {
            warn_unsupported_security(warned, warnings, scheme_name, "类型为 OpenID Connect");
            None
        }
        other => {
            let label = if other.is_empty() { "未知" } else { other };
            warn_unsupported_security(
                warned,
                warnings,
                scheme_name,
                &format!("类型 `{label}` 暂不支持"),
            );
            None
        }
    }
}

/// Pick the first supported scheme from a list of OpenAPI security requirements
/// (OR between entries, AND inside each entry).
fn map_security_requirements(
    requirements: &[Value],
    schemes: &Map<String, Value>,
    variables: &mut Vec<PostmanVariable>,
    warnings: &mut Vec<String>,
    warned: &mut BTreeSet<String>,
) -> Option<PostmanAuth> {
    for entry in requirements {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        for name in obj.keys() {
            let Some(scheme) = schemes.get(name) else {
                if warned.insert(format!("missing:{name}")) {
                    warnings.push(format!(
                        "安全方案 `{name}` 未在 securitySchemes / securityDefinitions 中定义，已跳过授权映射"
                    ));
                }
                continue;
            };
            if let Some(auth) =
                map_security_scheme(name, scheme, variables, warnings, warned)
            {
                return Some(auth);
            }
        }
    }
    None
}

fn form_fields_from_schema(
    root: &Value,
    schema: Option<&Value>,
    allow_files: bool,
    variables: &mut Vec<PostmanVariable>,
    warnings: &mut Vec<String>,
) -> Vec<PostmanFormField> {
    let Some(schema) = schema else {
        return Vec::new();
    };
    let Some(obj) = resolve_object(root, schema, warnings) else {
        return Vec::new();
    };
    let Some(props) = obj.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    for (key, prop) in props {
        let resolved = resolve_ref_value(root, prop, warnings);
        let prop_type = resolved.get("type").and_then(Value::as_str).unwrap_or("");
        let format = resolved.get("format").and_then(Value::as_str).unwrap_or("");
        let is_file = allow_files && prop_type == "string" && format == "binary";
        let example = resolved.get("example").cloned();
        if is_file {
            let src = example
                .map(|v| scalar_to_string(&v))
                .unwrap_or_default();
            fields.push(PostmanFormField {
                key: key.clone(),
                value: src,
                is_file: true,
                enabled: true,
            });
        } else {
            let sample = example.unwrap_or_else(|| generate_example(root, &resolved, warnings, 0));
            let value = match sample {
                Value::String(s) => s,
                Value::Null => placeholder(key),
                other => other.to_string(),
            };
            fields.push(PostmanFormField {
                key: key.clone(),
                value,
                is_file: false,
                enabled: true,
            });
        }
        add_variable(variables, key, String::new());
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var<'a>(collection: &'a PostmanCollection, key: &str) -> &'a str {
        collection
            .variables
            .iter()
            .find(|v| v.key == key)
            .map(|v| v.value.as_str())
            .unwrap_or_else(|| panic!("missing variable {key}"))
    }

    #[test]
    fn parses_openapi3_yaml_with_servers_params_bodies_refs_and_tests() {
        let doc = r#"
openapi: 3.0.3
info:
  title: 宠物商店
  description: 示例 API
  version: 1.2.3
servers:
  - url: https://{env}.example.com/v1
    variables:
      env:
        default: api
paths:
  /pets/{petId}:
    parameters:
      - name: petId
        in: path
        required: true
        schema: { type: string, example: pet-1 }
    get:
      summary: 获取宠物
      tags: [宠物]
      parameters:
        - name: verbose
          in: query
          schema: { type: boolean, default: false }
        - name: X-Trace
          in: header
          schema: { type: string }
      responses:
        '404': { description: missing }
        '200': { description: ok }
    post:
      operationId: updatePet
      tags: [宠物]
      parameters:
        - $ref: '#/components/parameters/PetId'
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: '#/components/schemas/Pet'
      responses:
        '201': { description: created }
  /pets:
    post:
      summary: 创建宠物
      requestBody:
        content:
          multipart/form-data:
            schema:
              type: object
              properties:
                name: { type: string, example: 小白 }
                photo: { type: string, format: binary }
      responses:
        '200': { description: ok }
components:
  parameters:
    PetId:
      name: petId
      in: path
      required: true
      schema: { type: string }
  schemas:
    Pet:
      type: object
      required: [name]
      properties:
        name: { type: string, example: 小白 }
        age: { type: integer }
        tags:
          type: array
          items: { type: string }
        owner:
          $ref: '#/components/schemas/Owner'
        optionalNote: { type: string }
    Owner:
      type: object
      properties:
        email: { type: string, format: email }
"#;
        let c = parse_openapi_document(doc).unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c.name, "宠物商店");
        assert_eq!(c.schema, "OpenAPI 3.0.3");
        assert!(c.description.contains("示例 API"));
        assert!(c.description.contains("OpenAPI 3.0.3 · API 1.2.3"));
        assert_eq!(c.folders, 1);
        assert_eq!(
            var(&c, "base_url"),
            "https://api.example.com/v1"
        );
        assert_eq!(var(&c, "petId"), "pet-1");
        assert_eq!(var(&c, "verbose"), "false");
        assert_eq!(var(&c, "X-Trace"), "");
        assert_eq!(c.requests.len(), 3);

        let get = c.requests.iter().find(|r| r.name == "获取宠物").unwrap();
        assert_eq!(get.method, "GET");
        assert_eq!(get.folder, vec!["宠物".to_string()]);
        assert_eq!(get.url, "{{base_url}}/pets/{{petId}}?verbose={{verbose}}");
        assert_eq!(
            get.headers,
            vec![("X-Trace".to_string(), "{{X-Trace}}".to_string())]
        );
        assert_eq!(get.body, PostmanBody::None);
        assert!(get.test_script.contains("Status code is 200"));
        assert!(get.test_script.contains("pm.response.code).to.equal(200)"));

        let update = c.requests.iter().find(|r| r.name == "updatePet").unwrap();
        assert_eq!(update.method, "POST");
        assert_eq!(update.url, "{{base_url}}/pets/{{petId}}");
        let PostmanBody::Raw {
            content_type,
            content,
        } = &update.body
        else {
            panic!("expected raw body, got {:?}", update.body);
        };
        assert_eq!(content_type, "application/json");
        let body: Value = serde_json::from_str(content).unwrap();
        assert_eq!(body["name"], "小白");
        assert_eq!(body["age"], 0);
        assert_eq!(body["tags"], json!([""]));
        assert_eq!(body["owner"]["email"], "user@example.com");
        assert_eq!(body["optionalNote"], "");
        assert!(update.test_script.contains("Status code is 201"));

        let create = c.requests.iter().find(|r| r.name == "创建宠物").unwrap();
        assert_eq!(
            create.body,
            PostmanBody::FormData {
                fields: vec![
                    PostmanFormField {
                        key: "name".into(),
                        value: "小白".into(),
                        is_file: false,
                        enabled: true,
                    },
                    PostmanFormField {
                        key: "photo".into(),
                        value: String::new(),
                        is_file: true,
                        enabled: true,
                    },
                ]
            }
        );
        assert!(create.folder.is_empty());
        assert!(create.test_script.contains("Status code is 200"));
    }

    #[test]
    fn parses_swagger2_json_with_host_basepath_formdata_and_body_param() {
        let doc = json!({
            "swagger": "2.0",
            "info": { "title": "旧版接口", "version": "1.0" },
            "host": "api.old.example.com",
            "basePath": "/v2",
            "schemes": ["http", "https"],
            "consumes": ["application/json"],
            "paths": {
                "/upload": {
                    "post": {
                        "summary": "上传附件",
                        "tags": ["文件"],
                        "consumes": ["multipart/form-data"],
                        "parameters": [
                            { "name": "title", "in": "formData", "type": "string", "default": "报告" },
                            { "name": "file", "in": "formData", "type": "file" },
                            { "name": "X-Client", "in": "header", "type": "string", "default": "web" }
                        ],
                        "responses": { "200": { "description": "ok" } }
                    }
                },
                "/users/{id}": {
                    "put": {
                        "summary": "更新用户",
                        "tags": ["用户"],
                        "parameters": [
                            { "name": "id", "in": "path", "required": true, "type": "integer", "default": 42 },
                            { "name": "body", "in": "body", "schema": { "$ref": "#/definitions/User" } }
                        ],
                        "responses": { "204": { "description": "updated" } }
                    }
                }
            },
            "definitions": {
                "User": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "example": "林" },
                        "active": { "type": "boolean" }
                    }
                }
            }
        });
        let c = parse_openapi_document(&doc.to_string()).unwrap();
        assert!(c.warnings.is_empty(), "{:?}", c.warnings);
        assert_eq!(c.name, "旧版接口");
        assert_eq!(c.schema, "Swagger 2.0");
        assert_eq!(c.folders, 2);
        assert_eq!(var(&c, "base_url"), "http://api.old.example.com/v2");
        assert_eq!(var(&c, "id"), "42");
        assert_eq!(var(&c, "X-Client"), "web");

        let upload = c.requests.iter().find(|r| r.name == "上传附件").unwrap();
        assert_eq!(
            upload.headers,
            vec![("X-Client".to_string(), "{{X-Client}}".to_string())]
        );
        assert_eq!(
            upload.body,
            PostmanBody::FormData {
                fields: vec![
                    PostmanFormField {
                        key: "title".into(),
                        value: "报告".into(),
                        is_file: false,
                        enabled: true,
                    },
                    PostmanFormField {
                        key: "file".into(),
                        value: String::new(),
                        is_file: true,
                        enabled: true,
                    },
                ]
            }
        );
        assert!(upload.test_script.contains("Status code is 200"));

        let update = c.requests.iter().find(|r| r.name == "更新用户").unwrap();
        assert_eq!(update.method, "PUT");
        assert_eq!(update.url, "{{base_url}}/users/{{id}}");
        let PostmanBody::Raw {
            content_type,
            content,
        } = &update.body
        else {
            panic!("expected raw body, got {:?}", update.body);
        };
        assert_eq!(content_type, "application/json");
        let body: Value = serde_json::from_str(content).unwrap();
        assert_eq!(body["name"], "林");
        assert_eq!(body["active"], true);
        assert!(update.test_script.contains("Status code is 204"));
    }

    #[test]
    fn openapi3_urlencoded_and_multiple_servers_warning() {
        let doc = r#"
openapi: 3.1.0
info:
  title: 登录服务
servers:
  - url: https://api.example.com/
  - url: https://backup.example.com/
paths:
  /login:
    post:
      summary: 登录
      requestBody:
        content:
          application/x-www-form-urlencoded:
            schema:
              type: object
              properties:
                username: { type: string, example: alice }
                remember: { type: boolean }
      responses:
        '200': { description: ok }
        '400': { description: bad request }
  /ping:
    get:
      summary: Ping
      responses: {}
"#;
        let c = parse_openapi_document(doc).unwrap();
        assert_eq!(c.schema, "OpenAPI 3.1.0");
        assert_eq!(var(&c, "base_url"), "https://api.example.com");
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("检测到 2 个服务器地址")));
        assert_eq!(c.requests.len(), 2);
        let login = c.requests.iter().find(|r| r.name == "登录").unwrap();
        // Field order follows the map implementation (workspace builds enable
        // serde_json's preserve_order), so assert by key rather than position.
        let PostmanBody::UrlEncoded { fields } = &login.body else {
            panic!("expected urlencoded body, got {:?}", login.body);
        };
        assert_eq!(fields.len(), 2);
        let username = fields.iter().find(|f| f.key == "username").unwrap();
        assert_eq!(username.value, "alice");
        assert!(!username.is_file && username.enabled);
        let remember = fields.iter().find(|f| f.key == "remember").unwrap();
        assert_eq!(remember.value, "true");
        assert!(!remember.is_file && remember.enabled);
        assert!(login.test_script.contains("Status code is 200"));
        let ping = c.requests.iter().find(|r| r.name == "Ping").unwrap();
        assert_eq!(ping.url, "{{base_url}}/ping");
        assert_eq!(ping.test_script, "");
    }

    #[test]
    fn reports_clear_errors_for_invalid_documents() {
        assert!(parse_openapi_document("   ").unwrap_err().contains("文件内容为空"));
        assert!(parse_openapi_document("[]").unwrap_err().contains("顶层应为对象"));
        assert!(parse_openapi_document("{}").unwrap_err().contains("缺少 `openapi` 或 `swagger`"));
        assert!(parse_openapi_document(r#"{"openapi":"2.0"}"#)
            .unwrap_err()
            .contains("仅支持 OpenAPI 3.x"));
        assert!(parse_openapi_document(r#"{"swagger":"1.2"}"#)
            .unwrap_err()
            .contains("仅支持 Swagger 2.0"));
        assert!(parse_openapi_document(r#"{"openapi":"3.0.0","info":{"title":"x"}}"#)
            .unwrap_err()
            .contains("缺少 `paths` 对象"));
        assert!(parse_openapi_document("openapi: [unclosed")
            .unwrap_err()
            .contains("解析 YAML 失败"));

        let empty = parse_openapi_document(r#"{"openapi":"3.0.0","info":{"title":"空"},"paths":{}}"#)
            .unwrap();
        assert!(empty.requests.is_empty());
        assert!(empty.warnings.iter().any(|w| w.contains("`paths` 为空")));
        assert!(empty.warnings.iter().any(|w| w.contains("未定义服务器地址")));
    }

    #[test]
    fn cyclic_and_unresolved_refs_and_security_schemes_warn_without_crashing() {
        let doc = r#"
openapi: 3.0.0
info:
  title: 引用测试
servers:
  - url: https://api.example.com
security:
  - bearerAuth: []
paths:
  /nodes:
    post:
      summary: 创建节点
      parameters:
        - $ref: '#/components/parameters/Missing'
      requestBody:
        content:
          application/json:
            schema:
              $ref: '#/components/schemas/Node'
      responses:
        '200': { description: ok }
components:
  securitySchemes:
    bearerAuth:
      type: http
      scheme: bearer
  schemas:
    Node:
      type: object
      properties:
        child:
          $ref: '#/components/schemas/Node'
        missing:
          $ref: '#/components/schemas/Nope'
"#;
        let c = parse_openapi_document(doc).unwrap();
        assert_eq!(c.requests.len(), 1);
        let req = &c.requests[0];
        let PostmanBody::Raw { content, .. } = &req.body else {
            panic!("expected raw body");
        };
        let _: Value = serde_json::from_str(content).expect("body should still be valid JSON");
        assert!(!c.warnings.iter().any(|w| w.contains("安全方案")));
        let bearer = PostmanAuth::Bearer {
            token: "{{bearer_token}}".into(),
        };
        assert_eq!(c.auth, Some(bearer.clone()));
        assert_eq!(req.auth, Some(bearer));
        assert!(c.variables.iter().any(|v| v.key == "bearer_token"));
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("无法解析 `$ref`：") && w.contains("Missing")));
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("无法解析 `$ref`：") && w.contains("Nope")));
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("schema 嵌套层级过深")));
    }

    #[test]
    fn openapi_security_schemes_map_bearer_basic_apikey_and_operation_overrides() {
        let doc = r#"
openapi: 3.0.3
info:
  title: 安全方案测试
servers:
  - url: https://api.example.com
security:
  - bearerAuth: []
paths:
  /inherited:
    get:
      summary: 继承
      responses:
        '200': { description: ok }
  /none:
    get:
      summary: 显式无授权
      security: []
      responses:
        '200': { description: ok }
  /basic:
    post:
      summary: 基础认证
      security:
        - basicAuth: []
      responses:
        '200': { description: ok }
  /header-key:
    get:
      summary: 请求头 Key
      security:
        - headerKey: []
      responses:
        '200': { description: ok }
  /query-key:
    get:
      summary: 查询 Key
      security:
        - queryKey: []
      responses:
        '200': { description: ok }
  /oauth:
    get:
      summary: OAuth
      security:
        - oauth: []
      responses:
        '200': { description: ok }
components:
  securitySchemes:
    bearerAuth:
      type: http
      scheme: bearer
    basicAuth:
      type: http
      scheme: basic
    headerKey:
      type: apiKey
      in: header
      name: X-API-Key
    queryKey:
      type: apiKey
      in: query
      name: api_key
    oauth:
      type: oauth2
      flows: {}
"#;
        let c = parse_openapi_document(doc).unwrap();
        let bearer = PostmanAuth::Bearer {
            token: "{{bearer_token}}".into(),
        };
        assert_eq!(c.auth, Some(bearer.clone()));
        let by_name = |name: &str| {
            c.requests
                .iter()
                .find(|r| r.name == name)
                .unwrap_or_else(|| panic!("missing request {name}"))
        };
        assert_eq!(by_name("继承").auth, Some(bearer));
        assert_eq!(by_name("显式无授权").auth, Some(PostmanAuth::NoAuth));
        assert_eq!(
            by_name("基础认证").auth,
            Some(PostmanAuth::Basic {
                username: "{{basic_username}}".into(),
                password: "{{basic_password}}".into(),
            })
        );
        assert_eq!(
            by_name("请求头 Key").auth,
            Some(PostmanAuth::ApiKey {
                key: "X-API-Key".into(),
                value: "{{x_api_key}}".into(),
                in_query: false,
            })
        );
        assert_eq!(
            by_name("查询 Key").auth,
            Some(PostmanAuth::ApiKey {
                key: "api_key".into(),
                value: "{{api_key}}".into(),
                in_query: true,
            })
        );
        assert_eq!(by_name("OAuth").auth, None);

        for key in [
            "bearer_token",
            "basic_username",
            "basic_password",
            "x_api_key",
            "api_key",
        ] {
            let var = c
                .variables
                .iter()
                .find(|v| v.key == key)
                .unwrap_or_else(|| panic!("missing security variable {key}"));
            assert!(var.value.is_empty(), "security variable {key} should be empty");
        }
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("安全方案 `oauth`") && w.contains("未自动映射")));
        assert!(!c.warnings.iter().any(|w| w.contains("`bearerAuth`")));
    }

    #[test]
    fn swagger2_security_definitions_map_api_key_and_basic() {
        let doc = r#"
swagger: '2.0'
info:
  title: Swagger 安全
host: api.example.com
basePath: /v2
schemes: [https]
security:
  - apiKeyQuery: []
paths:
  /items:
    get:
      summary: 列表
      responses:
        '200': { description: ok }
  /secure:
    get:
      summary: 基础
      security:
        - basicDef: []
      responses:
        '200': { description: ok }
securityDefinitions:
  apiKeyQuery:
    type: apiKey
    in: query
    name: access_token
  basicDef:
    type: basic
"#;
        let c = parse_openapi_document(doc).unwrap();
        let api_key = PostmanAuth::ApiKey {
            key: "access_token".into(),
            value: "{{access_token}}".into(),
            in_query: true,
        };
        assert_eq!(c.auth, Some(api_key.clone()));
        assert_eq!(c.requests[0].auth, Some(api_key));
        assert_eq!(
            c.requests[1].auth,
            Some(PostmanAuth::Basic {
                username: "{{basic_username}}".into(),
                password: "{{basic_password}}".into(),
            })
        );
        for key in ["access_token", "basic_username", "basic_password"] {
            assert!(
                c.variables.iter().any(|v| v.key == key),
                "missing security variable {key}"
            );
        }
        assert!(!c.warnings.iter().any(|w| w.contains("安全方案")));
    }

    #[test]
    fn openapi_and_swagger_graphql_request_bodies_are_mapped() {
        let doc = r#"
openapi: 3.0.3
info:
  title: GraphQL API
  version: '1.0'
servers:
  - url: https://api.example.com
paths:
  /graphql:
    post:
      requestBody:
        content:
          application/json:
            schema:
              type: object
              properties:
                query:
                  type: string
                  example: '{ viewer { id } }'
                variables:
                  type: object
                  example:
                    id: '1'
      responses:
        '200': { description: ok }
  /graphql-raw:
    post:
      requestBody:
        content:
          application/graphql:
            example: |
              query Users { users { id name } }
      responses:
        '200': { description: ok }
  /graphql-empty:
    post:
      requestBody:
        content:
          application/graphql: {}
      responses:
        '200': { description: ok }
  /normal-json:
    post:
      requestBody:
        content:
          application/json:
            schema:
              type: object
              properties:
                name: { type: string, example: alice }
      responses:
        '200': { description: ok }
"#;
        let c = parse_openapi_document(doc).unwrap();
        let request = |path: &str| {
            c.requests
                .iter()
                .find(|r| r.url.ends_with(path))
                .unwrap_or_else(|| panic!("missing request for {path}"))
        };
        let envelope = request("/graphql");
        match &envelope.body {
            PostmanBody::Graphql { query, variables } => {
                assert_eq!(query, "{ viewer { id } }");
                assert!(variables.contains("\"id\": \"1\""), "{variables}");
            }
            other => panic!("expected GraphQL envelope body, got {other:?}"),
        }
        let raw = request("/graphql-raw");
        match &raw.body {
            PostmanBody::Graphql { query, variables } => {
                assert!(query.contains("query Users { users { id name } }"), "{query}");
                assert!(variables.is_empty());
            }
            other => panic!("expected raw GraphQL body, got {other:?}"),
        }
        let empty = request("/graphql-empty");
        match &empty.body {
            PostmanBody::Graphql { query, .. } => {
                assert!(query.contains("__typename"), "{query}");
            }
            other => panic!("expected placeholder GraphQL body, got {other:?}"),
        }
        assert!(c
            .warnings
            .iter()
            .any(|w| w.contains("GraphQL 请求体") && w.contains("占位查询")));
        // Non-GraphQL JSON request bodies stay regular raw JSON.
        match &request("/normal-json").body {
            PostmanBody::Raw { content_type, content } => {
                assert_eq!(content_type, "application/json");
                assert!(content.contains("alice"));
            }
            other => panic!("expected raw JSON body, got {other:?}"),
        }

        let swagger = r#"
swagger: '2.0'
info:
  title: Swagger GraphQL
  version: '1.0'
host: api.example.com
basePath: /v1
schemes: [https]
paths:
  /gql:
    post:
      consumes: [application/graphql]
      parameters:
        - in: body
          name: body
          schema:
            type: string
            example: 'query { ping }'
      responses:
        '200': { description: ok }
"#;
        let sw = parse_openapi_document(swagger).unwrap();
        match &sw.requests[0].body {
            PostmanBody::Graphql { query, variables } => {
                assert_eq!(query, "query { ping }");
                assert!(variables.is_empty());
            }
            other => panic!("expected Swagger GraphQL body, got {other:?}"),
        }
    }
}

fn normalize_graphql_query(query: String, media_label: &str, warnings: &mut Vec<String>) -> String {
    if query.trim().is_empty() || query.trim() == "string" {
        warnings.push(format!(
            "GraphQL 请求体（{media_label}）缺少有效查询示例，已写入占位查询"
        ));
        "query {\n  __typename\n}".to_string()
    } else {
        query
    }
}

fn graphql_payload_from_value(value: &Value, allow_query_only: bool) -> Option<(String, String)> {
    let obj = value.as_object()?;
    let query = obj.get("query")?.as_str()?.to_string();
    if !allow_query_only && !obj.contains_key("variables") && !obj.contains_key("operationName") {
        return None;
    }
    let variables = match obj.get("variables") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    Some((query, variables))
}

fn graphql_body_from_value(
    example: &Value,
    graphql_media: bool,
    media_label: &str,
    warnings: &mut Vec<String>,
) -> Option<PostmanBody> {
    if graphql_media {
        if let Value::Object(_) = example {
            if let Some((query, variables)) =
                graphql_payload_from_value(example, true)
            {
                return Some(PostmanBody::Graphql {
                    query: normalize_graphql_query(query, media_label, warnings),
                    variables,
                });
            }
        }
        let raw_query = match example {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        return Some(PostmanBody::Graphql {
            query: normalize_graphql_query(raw_query, media_label, warnings),
            variables: String::new(),
        });
    }
    graphql_payload_from_value(example, false).map(|(query, variables)| PostmanBody::Graphql {
        query: normalize_graphql_query(query, media_label, warnings),
        variables,
    })
}

fn schema_looks_graphql(root_value: &Value, schema: &Value) -> bool {
    let mut ignored = Vec::new();
    let Some(obj) = resolve_object(root_value, schema, &mut ignored) else {
        return false;
    };
    let Some(props) = obj.get("properties").and_then(Value::as_object) else {
        return false;
    };
    props.contains_key("query")
        && (props.contains_key("variables") || props.contains_key("operationName"))
}

fn graphql_body_from_media(
    root_value: &Value,
    media_type: &str,
    media: &Value,
    warnings: &mut Vec<String>,
) -> Option<PostmanBody> {
    let lower = media_type.to_ascii_lowercase();
    let graphql_media = lower.contains("graphql");
    if !graphql_media {
        if !lower.contains("json") {
            return None;
        }
        let example_shape = media
            .get("example")
            .and_then(|e| e.get("query"))
            .is_some()
            || media
                .get("examples")
                .and_then(Value::as_object)
                .and_then(|m| m.values().next())
                .and_then(|e| e.get("value"))
                .and_then(|v| v.get("query"))
                .is_some();
        let schema_shape = media
            .get("schema")
            .map(|s| schema_looks_graphql(root_value, s))
            .unwrap_or(false);
        if !example_shape && !schema_shape {
            return None;
        }
    }
    let example = media
        .get("example")
        .cloned()
        .or_else(|| {
            media
                .get("examples")
                .and_then(Value::as_object)
                .and_then(|m| m.values().next())
                .and_then(|e| e.get("value"))
                .cloned()
        })
        .or_else(|| {
            media
                .get("schema")
                .map(|s| generate_example(root_value, s, warnings, 0))
        })
        .unwrap_or(Value::Null);
    graphql_body_from_value(&example, graphql_media, media_type, warnings)
}

fn response_test_script(op: &Map<String, Value>) -> String {
    let Some(responses) = op.get("responses").and_then(Value::as_object) else {
        return String::new();
    };
    let mut ok_code: Option<u16> = None;
    let mut first_code: Option<u16> = None;
    for key in responses.keys() {
        if let Ok(code) = key.parse::<u16>() {
            if first_code.is_none() {
                first_code = Some(code);
            }
            if (200..300).contains(&code) && ok_code.is_none_or(|current| code < current) {
                ok_code = Some(code);
            }
        }
    }
    let Some(code) = ok_code.or(first_code) else {
        return String::new();
    };
    format!(
        "pm.test(\"Status code is {code}\", () => {{\n  pm.expect(pm.response.code).to.equal({code});\n}});"
    )
}

#[cfg(test)]
mod external_ref_tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-openapi-extref-{label}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolves_external_refs_nested_local_refs_and_cycles() {
        let dir = temp_dir("resolve");
        std::fs::create_dir_all(dir.join("schemas")).unwrap();
        std::fs::write(
            dir.join("schemas/user.yaml"),
            r#"
User:
  type: object
  required: [id, name, address]
  properties:
    id:
      type: string
      example: u-1
    name:
      type: string
    address:
      $ref: '#/Address'
Address:
  type: object
  properties:
    city:
      type: string
      example: "上海"
"#,
        )
        .unwrap();
        let main = r#"
openapi: 3.0.3
info:
  title: External Refs
  version: 1.0.0
servers:
  - url: https://api.example.com
paths:
  /users:
    post:
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: './schemas/user.yaml#/User'
      responses:
        '200':
          description: ok
"#;
        let resolved = resolve_openapi_external_refs(main, &dir).unwrap();
        assert!(resolved.contains("\"city\""), "{resolved}");
        assert!(resolved.contains("上海"), "{resolved}");
        let collection = parse_openapi_document(&resolved).unwrap();
        assert_eq!(collection.requests.len(), 1);
        let body = format!("{:?}", collection.requests[0].body);
        assert!(body.contains("u-1"), "{body}");
        assert!(body.contains("city") || body.contains("上海"), "{body}");

        // Missing external file stays unresolved and yields a parser warning.
        let missing = r#"
openapi: 3.0.3
info: { title: Missing, version: 1.0.0 }
paths:
  /x:
    post:
      requestBody:
        required: true
        content:
          application/json:
            schema:
              $ref: './missing.yaml#/X'
      responses:
        '200':
          description: ok
"#;
        let resolved_missing = resolve_openapi_external_refs(missing, &dir).unwrap();
        assert!(resolved_missing.contains("./missing.yaml#/X"));
        let collection = parse_openapi_document(&resolved_missing).unwrap();
        assert!(collection
            .warnings
            .iter()
            .any(|w| w.contains("无法解析") && w.contains("./missing.yaml#/X")));

        // Cyclic external refs terminate with an empty object.
        std::fs::write(
            dir.join("cycle.yaml"),
            "Node:\n  type: object\n  properties:\n    next:\n      $ref: './cycle.yaml#/Node'\n",
        )
        .unwrap();
        let cyclic = r#"
openapi: 3.0.3
info: { title: Cycle, version: 1.0.0 }
paths:
  /c:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema:
                $ref: './cycle.yaml#/Node'
"#;
        let resolved_cycle = resolve_openapi_external_refs(cyclic, &dir).unwrap();
        assert!(resolved_cycle.contains("next"), "{resolved_cycle}");
        assert!(parse_openapi_document(&resolved_cycle).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
