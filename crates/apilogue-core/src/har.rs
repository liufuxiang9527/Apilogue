//! HAR 1.2 import (IO-08): browser network archive → [`PostmanCollection`].
//!
//! The parsed collection flows through the same preview / compatibility /
//! submit pipeline as Postman and OpenAPI imports.

use crate::postman::{
    PostmanBody, PostmanCollection, PostmanFormField, PostmanRequest, PostmanResponse,
};
use serde_json::Value;

/// Heuristic used by the import page to suggest the HAR tab for a mismatched
/// document (does not replace strict validation in [`parse_har_document`]).
pub fn looks_like_har(text: &str) -> bool {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("log")
                .and_then(|log| log.get("entries"))
                .map(|entries| entries.is_array())
        })
        .unwrap_or(false)
}

fn nonempty_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn header_name_skipped(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.is_empty()
        || lower.starts_with(':')
        || matches!(
            lower.as_str(),
            "host"
                | "content-length"
                | "connection"
                | "accept-encoding"
                | "transfer-encoding"
                | "keep-alive"
                | "proxy-connection"
                | "upgrade"
        )
}

fn har_request_name(url: &str, fallback_index: usize) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return format!("请求 #{}", fallback_index + 1);
    }
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let path = parsed.path().trim_end_matches('/');
        if !path.is_empty() && path != "/" {
            return path.trim_start_matches('/').chars().take(60).collect();
        }
        if let Some(host) = parsed.host_str() {
            if !host.is_empty() {
                return host.to_string();
            }
        }
    }
    trimmed.chars().take(60).collect()
}

fn header_pairs(value: &Value) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    for header in value
        .get("headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(name) = nonempty_str(header, "name") else {
            continue;
        };
        let value = header
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if header_name_skipped(name) {
            continue;
        }
        headers.push((name.to_string(), value));
    }
    headers
}

fn append_query_if_missing(url: &str, request: &Value) -> String {
    if url.contains('?') {
        return url.to_string();
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    let mut any = false;
    for query in request
        .get("queryString")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if query.get("disabled").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let Some(name) = query.get("name").and_then(Value::as_str) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let value = query
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("");
        serializer.append_pair(name, value);
        any = true;
    }
    let query = serializer.finish();
    if any {
        format!("{url}?{query}")
    } else {
        url.to_string()
    }
}

fn body_from_post_data(post_data: &Value, warnings: &mut Vec<String>, request_label: &str) -> PostmanBody {
    let mime = post_data
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let text = post_data
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_string);
    let params = post_data
        .get("params")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let is_multipart = mime.contains("multipart/form-data");
    let is_urlencoded = mime.contains("application/x-www-form-urlencoded");
    if is_multipart {
        if !params.is_empty() {
            let mut fields = Vec::new();
            let mut files = 0usize;
            for param in &params {
                let key = param
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if key.is_empty() {
                    continue;
                }
                let file_name = param
                    .get("fileName")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let value = param
                    .get("value")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| file_name.map(str::to_string))
                    .unwrap_or_default();
                if file_name.is_some() {
                    files += 1;
                }
                fields.push(PostmanFormField {
                    key,
                    value,
                    is_file: file_name.is_some(),
                    enabled: true,
                });
            }
            if files > 0 {
                warnings.push(format!(
                    "请求 `{request_label}` 的 multipart 表单包含 {files} 个文件字段：HAR 仅保存文件名，导入后请重新选择本地文件"
                ));
            }
            return PostmanBody::FormData { fields };
        }
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            warnings.push(format!(
                "请求 `{request_label}` 的 multipart 请求体缺少参数结构，已按原始文本导入"
            ));
            return PostmanBody::Raw {
                content_type: "multipart/form-data".into(),
                content: text,
            };
        }
        return PostmanBody::None;
    }
    if is_urlencoded {
        let mut fields = Vec::new();
        if !params.is_empty() {
            for param in &params {
                if param.get("disabled").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let Some(key) = param
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                else {
                    continue;
                };
                let value = param
                    .get("value")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                fields.push(PostmanFormField {
                    key: key.to_string(),
                    value,
                    is_file: false,
                    enabled: true,
                });
            }
        } else if let Some(text) = text.as_deref().filter(|t| !t.trim().is_empty()) {
            for (key, value) in url::form_urlencoded::parse(text.as_bytes()) {
                fields.push(PostmanFormField {
                    key: key.to_string(),
                    value: value.to_string(),
                    is_file: false,
                    enabled: true,
                });
            }
        }
        if !fields.is_empty() {
            return PostmanBody::UrlEncoded { fields };
        }
    }
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return PostmanBody::None;
    };
    let content_type = if mime.contains("json") {
        "application/json".to_string()
    } else if !mime.is_empty() {
        mime.split(';').next().unwrap_or("text/plain").trim().to_string()
    } else if text.trim_start().starts_with('{') || text.trim_start().starts_with('[') {
        "application/json".to_string()
    } else {
        "text/plain".to_string()
    };
    if !content_type.is_empty() && content_type != "text/plain" && !mime.contains("json") {
        warnings.push(format!(
            "请求 `{request_label}` 的请求体按原始文本导入（Content-Type: {content_type}）"
        ));
    }
    PostmanBody::Raw {
        content_type,
        content: text,
    }
}

/// Parse a HAR 1.2 archive into the shared import collection model.
pub fn parse_har_document(text: &str) -> Result<PostmanCollection, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|err| format!("HAR 文件不是有效 JSON：{err}（第 {} 行第 {} 列）", err.line(), err.column()))?;
    let root = value
        .as_object()
        .ok_or_else(|| "HAR 文件顶层必须是 JSON 对象（需要 `log` 字段）".to_string())?;
    let log = root
        .get("log")
        .and_then(Value::as_object)
        .ok_or_else(|| "HAR 文件缺少 `log` 对象".to_string())?;
    let entries = log
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| "HAR 文件缺少 `log.entries` 数组".to_string())?;
    if entries.is_empty() {
        return Err("HAR 文件中没有可导入的请求（log.entries 为空）".to_string());
    }

    let version = nonempty_str(&value["log"], "version").unwrap_or("1.2");
    let creator = log.get("creator");
    let creator_name = creator
        .and_then(|c| nonempty_str(c, "name"))
        .unwrap_or("");
    let creator_version = creator
        .and_then(|c| nonempty_str(c, "version"))
        .unwrap_or("");
    let creator_label = match (creator_name.is_empty(), creator_version.is_empty()) {
        (false, false) => format!("{creator_name} {creator_version}"),
        (false, true) => creator_name.to_string(),
        _ => "未知工具".to_string(),
    };

    let mut page_titles = std::collections::BTreeMap::<String, String>::new();
    if let Some(pages) = log.get("pages").and_then(Value::as_array) {
        for page in pages {
            let id = page.get("id").and_then(Value::as_str).unwrap_or("").trim();
            let title = page.get("title").and_then(Value::as_str).unwrap_or("").trim();
            if !id.is_empty() && !title.is_empty() {
                page_titles.insert(id.to_string(), title.to_string());
            }
        }
    }
    let first_page_title = page_titles.values().next().cloned().unwrap_or_default();
    let collection_name = if !first_page_title.is_empty() {
        first_page_title
    } else if !creator_name.is_empty() {
        format!("{creator_name} HAR")
    } else {
        "HAR 导入".to_string()
    };

    let mut warnings = Vec::new();
    let mut requests = Vec::new();
    let mut skipped = 0usize;
    for (index, entry) in entries.iter().enumerate() {
        let Some(request) = entry.get("request") else {
            skipped += 1;
            warnings.push(format!("第 {} 条记录缺少 `request`，已跳过", index + 1));
            continue;
        };
        let Some(raw_url) = nonempty_str(request, "url") else {
            skipped += 1;
            warnings.push(format!("第 {} 条记录缺少请求 URL，已跳过", index + 1));
            continue;
        };
        let method = nonempty_str(request, "method")
            .unwrap_or("GET")
            .to_ascii_uppercase();
        let url = append_query_if_missing(raw_url, request);
        let name = har_request_name(&url, requests.len());
        let headers = header_pairs(request);
        let mut body = PostmanBody::None;
        if let Some(post_data) = request.get("postData").filter(|v| v.is_object()) {
            body = body_from_post_data(post_data, &mut warnings, &name);
        }
        let folder = entry
            .get("pageref")
            .and_then(Value::as_str)
            .and_then(|id| page_titles.get(id.trim()))
            .cloned()
            .into_iter()
            .collect::<Vec<_>>();
        let responses = response_example_from_har(entry).into_iter().collect();
        requests.push(PostmanRequest {
            name,
            description: String::new(),
            folder,
            method,
            url,
            headers,
            body,
            auth: None,
            timeout_ms: None,
            follow_redirects: true,
            pre_request_script: String::new(),
            test_script: String::new(),
            responses,
        });
    }
    if requests.is_empty() {
        return Err("HAR 文件中没有可导入的有效请求".to_string());
    }
    if skipped > 0 {
        warnings.push(format!("共跳过 {skipped} 条无效记录"));
    }
    let folder_count = requests
        .iter()
        .filter_map(|r| r.folder.first().cloned())
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    Ok(PostmanCollection {
        name: collection_name,
        description: format!(
            "HAR {version} · 由 {creator_label} 导出 · 共导入 {} 条请求",
            requests.len()
        ),
        schema: "HAR 1.2".into(),
        folders: folder_count,
        pre_request_script: String::new(),
        test_script: String::new(),
        requests,
        variables: Vec::new(),
        auth: None,
        warnings,
    })
}

fn response_example_from_har(entry: &Value) -> Option<PostmanResponse> {
    let response = entry.get("response")?.as_object()?;
    let status = response
        .get("status")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u16;
    let status_text = response
        .get("statusText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let headers: Vec<(String, String)> = response
        .get("headers")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|header| {
                    let name = header.get("name").and_then(Value::as_str)?.trim();
                    if name.is_empty() || name.starts_with(':') {
                        return None;
                    }
                    let value = header
                        .get("value")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    Some((name.to_string(), value))
                })
                .collect()
        })
        .unwrap_or_default();
    let body = response
        .get("content")
        .and_then(|content| content.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let elapsed_ms = entry.get("time").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
    });
    if status == 0 && status_text.is_empty() && headers.is_empty() && body.is_empty() {
        return None;
    }
    let label = if status_text.is_empty() {
        format!("HAR {status}")
    } else {
        format!("{status} {status_text}")
    };
    Some(PostmanResponse {
        name: label,
        status,
        status_text,
        headers,
        body,
        elapsed_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_har() -> String {
        serde_json::json!({
            "log": {
                "version": "1.2",
                "creator": { "name": "Chrome DevTools", "version": "120.0" },
                "pages": [
                    { "id": "page_1", "title": "用户管理" },
                    { "id": "page_2", "title": "订单管理" }
                ],
                "entries": [
                    {
                        "pageref": "page_1",
                        "request": {
                            "method": "GET",
                            "url": "https://api.example.com/v1/users?page=2",
                            "headers": [
                                { "name": ":method", "value": "GET" },
                                { "name": "Host", "value": "api.example.com" },
                                { "name": "Accept", "value": "application/json" },
                                { "name": "X-Trace", "value": "abc" }
                            ],
                            "queryString": [{ "name": "page", "value": "2" }]
                        },
                        "response": {
                            "status": 200,
                            "statusText": "OK",
                            "headers": [
                                { "name": ":status", "value": "200" },
                                { "name": "Content-Type", "value": "application/json" }
                            ],
                            "content": {
                                "mimeType": "application/json",
                                "text": "{\"items\":[]}"
                            }
                        },
                        "time": 123.4
                    },
                    {
                        "pageref": "page_1",
                        "request": {
                            "method": "post",
                            "url": "https://api.example.com/v1/users",
                            "headers": [
                                { "name": "Content-Type", "value": "application/json" }
                            ],
                            "postData": {
                                "mimeType": "application/json",
                                "text": "{\"name\":\"林知夏\",\"age\":18}"
                            }
                        }
                    },
                    {
                        "pageref": "page_2",
                        "request": {
                            "method": "POST",
                            "url": "https://api.example.com/v1/orders",
                            "headers": [],
                            "postData": {
                                "mimeType": "application/x-www-form-urlencoded",
                                "params": [
                                    { "name": "sku", "value": "A-1" },
                                    { "name": "qty", "value": "2" }
                                ]
                            }
                        }
                    },
                    {
                        "pageref": "page_2",
                        "request": {
                            "method": "POST",
                            "url": "https://api.example.com/upload",
                            "headers": [],
                            "postData": {
                                "mimeType": "multipart/form-data",
                                "params": [
                                    { "name": "note", "value": "hello" },
                                    { "name": "file", "fileName": "report.pdf" }
                                ]
                            }
                        }
                    },
                    { "request": { "method": "GET" } },
                    {
                        "request": {
                            "method": "POST",
                            "url": "https://api.example.com/form",
                            "postData": {
                                "mimeType": "application/x-www-form-urlencoded",
                                "text": "a=1&b=hello+world"
                            }
                        }
                    }
                ]
            }
        })
        .to_string()
    }

    #[test]
    fn har_import_maps_pages_methods_headers_and_bodies() {
        let text = sample_har();
        assert!(looks_like_har(&text));
        let col = parse_har_document(&text).unwrap();
        assert_eq!(col.name, "用户管理");
        assert_eq!(col.schema, "HAR 1.2");
        assert_eq!(col.folders, 2);
        assert_eq!(col.requests.len(), 5);
        assert!(col
            .warnings
            .iter()
            .any(|w| w.contains("缺少请求 URL")));
        assert!(col.warnings.iter().any(|w| w.contains("report.pdf") || w.contains("文件字段")));

        let get = &col.requests[0];
        assert_eq!(get.name, "v1/users");
        assert_eq!(get.method, "GET");
        assert_eq!(get.url, "https://api.example.com/v1/users?page=2");
        assert_eq!(get.folder, vec!["用户管理".to_string()]);
        assert_eq!(
            get.headers,
            vec![
                ("Accept".to_string(), "application/json".to_string()),
                ("X-Trace".to_string(), "abc".to_string()),
            ]
        );
        assert_eq!(get.body, PostmanBody::None);
        assert_eq!(get.responses.len(), 1);
        assert_eq!(get.responses[0].status, 200);
        assert_eq!(get.responses[0].status_text, "OK");
        assert_eq!(
            get.responses[0].headers,
            vec![("Content-Type".to_string(), "application/json".to_string())]
        );
        assert_eq!(get.responses[0].body, "{\"items\":[]}");
        assert_eq!(get.responses[0].elapsed_ms, Some(123));
        assert!(col.requests[1].responses.is_empty());

        let post_json = &col.requests[1];
        assert_eq!(post_json.method, "POST");
        assert_eq!(
            post_json.body,
            PostmanBody::Raw {
                content_type: "application/json".into(),
                content: "{\"name\":\"林知夏\",\"age\":18}".into()
            }
        );
        let form = &col.requests[2];
        assert_eq!(form.folder, vec!["订单管理".to_string()]);
        match &form.body {
            PostmanBody::UrlEncoded { fields } => {
                assert_eq!(fields.len(), 2);
                assert_eq!(fields[0].key, "sku");
                assert_eq!(fields[1].value, "2");
            }
            other => panic!("expected urlencoded body, got {other:?}"),
        }
        let multipart = &col.requests[3];
        match &multipart.body {
            PostmanBody::FormData { fields } => {
                assert_eq!(fields.len(), 2);
                assert_eq!(fields[0].value, "hello");
                assert!(fields[1].is_file);
                assert_eq!(fields[1].value, "report.pdf");
            }
            other => panic!("expected form-data body, got {other:?}"),
        }
        let decoded_form = &col.requests[4];
        match &decoded_form.body {
            PostmanBody::UrlEncoded { fields } => {
                assert_eq!(fields[0].value, "1");
                assert_eq!(fields[1].value, "hello world");
            }
            other => panic!("expected decoded urlencoded body, got {other:?}"),
        }
    }

    #[test]
    fn har_import_appends_query_string_and_handles_minimal_documents() {
        let text = serde_json::json!({
            "log": {
                "version": "1.2",
                "entries": [
                    {
                        "request": {
                            "method": "PUT",
                            "url": "https://example.com/items",
                            "queryString": [
                                { "name": "q", "value": "a b" },
                                { "name": "disabled", "value": "x", "disabled": true }
                            ],
                            "postData": { "mimeType": "text/plain", "text": "plain body" }
                        }
                    }
                ]
            }
        })
        .to_string();
        let col = parse_har_document(&text).unwrap();
        assert_eq!(col.name, "HAR 导入");
        assert_eq!(col.requests.len(), 1);
        assert_eq!(col.requests[0].url, "https://example.com/items?q=a+b");
        assert_eq!(col.requests[0].name, "items");
        assert_eq!(
            col.requests[0].body,
            PostmanBody::Raw {
                content_type: "text/plain".into(),
                content: "plain body".into()
            }
        );
        assert!(col.requests[0].folder.is_empty());
    }

    #[test]
    fn har_import_rejects_invalid_or_empty_documents() {
        assert!(!looks_like_har("{\"log\":{\"entries\":{}}}"));
        assert!(!looks_like_har("not json"));
        assert!(parse_har_document("not json")
            .unwrap_err()
            .contains("不是有效 JSON"));
        assert!(parse_har_document("[]")
            .unwrap_err()
            .contains("顶层必须是 JSON 对象"));
        assert!(parse_har_document("{}")
            .unwrap_err()
            .contains("缺少 `log` 对象"));
        assert!(parse_har_document("{\"log\":{}}")
            .unwrap_err()
            .contains("缺少 `log.entries` 数组"));
        assert!(parse_har_document("{\"log\":{\"entries\":[]}}")
            .unwrap_err()
            .contains("没有可导入的请求"));
        assert!(parse_har_document("{\"log\":{\"entries\":[{}]}}")
            .unwrap_err()
            .contains("没有可导入的有效请求"));
    }
}
