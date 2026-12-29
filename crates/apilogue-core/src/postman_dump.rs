//! IO-05: Postman "Export Data" backup dumps (collections + environments +
//! globals in a single JSON document).

use crate::postman::{parse_postman_collection, PostmanCollection};
use crate::postman_env::{parse_postman_environment, PostmanEnvironment};
use serde_json::Value;

/// Parsed Postman data dump (the JSON produced by Postman's *Export Data*).
#[derive(Clone, Debug, Default)]
pub struct PostmanDump {
    pub collections: Vec<PostmanCollection>,
    pub environments: Vec<PostmanEnvironment>,
    /// Global variable blocks (normally one; some Postman versions wrap them
    /// in an array).
    pub globals: Vec<PostmanEnvironment>,
    pub skipped_collections: usize,
    pub skipped_environments: usize,
    pub warnings: Vec<String>,
}

impl PostmanDump {
    pub fn total_requests(&self) -> usize {
        self.collections.iter().map(|c| c.requests.len()).sum()
    }

    pub fn total_collection_variables(&self) -> usize {
        self.collections.iter().map(|c| c.variables.len()).sum()
    }

    pub fn total_environment_variables(&self) -> usize {
        self.environments.iter().map(|e| e.values.len()).sum()
    }

    pub fn total_global_variables(&self) -> usize {
        self.globals.iter().map(|g| g.values.len()).sum()
    }

    pub fn merge(&mut self, other: PostmanDump, source_label: &str) {
        self.collections.extend(other.collections);
        self.environments.extend(other.environments);
        self.globals.extend(other.globals);
        self.skipped_collections += other.skipped_collections;
        self.skipped_environments += other.skipped_environments;
        for warning in other.warnings {
            self.warnings.push(format!("{source_label}：{warning}"));
        }
    }
}

/// IO-05: detect a Postman *Export Data* backup dump. A dump has a top-level
/// `collections` (or `environments`) array and is not a single collection.
pub fn looks_like_postman_dump(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(obj) = value.as_object() else {
        return false;
    };
    let is_single_collection = obj.contains_key("info")
        && obj.get("item").map(|v| v.is_array()).unwrap_or(false);
    if is_single_collection {
        return false;
    }
    let collections_array = obj
        .get("collections")
        .map(|v| v.is_array())
        .unwrap_or(false);
    let environments_array = obj
        .get("environments")
        .map(|v| v.is_array())
        .unwrap_or(false);
    let globals_present = obj
        .get("globals")
        .map(|v| v.is_object() || v.is_array())
        .unwrap_or(false);
    collections_array || environments_array || (globals_present && obj.contains_key("info"))
}

/// IO-05: parse a Postman data dump JSON document.
pub fn parse_postman_dump(text: &str) -> Result<PostmanDump, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|err| format!("Postman 备份文件不是有效 JSON：{err}"))?;
    let Some(obj) = value.as_object() else {
        return Err("Postman 备份文件顶层必须是 JSON 对象".into());
    };
    let collections = obj.get("collections").and_then(|v| v.as_array());
    let environments = obj.get("environments").and_then(|v| v.as_array());
    let legacy_environments = obj.get("environment").and_then(|v| v.as_array());
    let globals_value = obj.get("globals");
    if collections.is_none()
        && environments.is_none()
        && legacy_environments.is_none()
        && globals_value.is_none()
    {
        return Err(
            "不是 Postman 数据备份：缺少 collections / environments / globals 数组".into(),
        );
    }
    let mut dump = PostmanDump::default();
    for (index, item) in collections.into_iter().flatten().enumerate() {
        match parse_postman_collection(&item.to_string()) {
            Ok(mut collection) => {
                if collection.name.trim().is_empty() {
                    collection.name = format!("导入集合 {}", index + 1);
                }
                dump.collections.push(collection);
            }
            Err(err) => {
                dump.skipped_collections += 1;
                dump.warnings
                    .push(format!("跳过第 {} 个集合：{err}", index + 1));
            }
        }
    }
    for array in [environments, legacy_environments].into_iter().flatten() {
        for (index, item) in array.iter().enumerate() {
            match parse_postman_environment(&item.to_string()) {
                Ok(mut env) => {
                    if env.name.trim().is_empty() || env.name == "导入的环境" {
                        env.name = format!("导入环境 {}", index + 1);
                    }
                    dump.environments.push(env);
                }
                Err(err) => {
                    dump.skipped_environments += 1;
                    dump.warnings
                        .push(format!("跳过第 {} 个环境：{err}", index + 1));
                }
            }
        }
    }
    fn push_globals(dump: &mut PostmanDump, raw: &Value, label: &str) {
        if !raw.is_object() {
            dump.warnings.push(format!("{label} 不是对象，已跳过"));
            return;
        }
        if raw.get("values").and_then(|v| v.as_array()).is_none() {
            dump.warnings.push(format!("{label} 缺少 values 数组，已跳过"));
            return;
        }
        match parse_postman_environment(&raw.to_string()) {
            Ok(mut env) => {
                if env.name.trim().is_empty() || env.name == "导入的环境" {
                    env.name = "全局变量".into();
                }
                dump.globals.push(env);
            }
            Err(err) => dump.warnings.push(format!("{label} 解析失败：{err}")),
        }
    }
    match globals_value {
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                push_globals(&mut dump, item, &format!("第 {} 个全局变量块", index + 1));
            }
        }
        Some(Value::Object(_)) => {
            let raw = globals_value.cloned().unwrap_or(Value::Null);
            push_globals(&mut dump, &raw, "全局变量");
        }
        _ => {}
    }
    if dump.collections.is_empty()
        && dump.environments.is_empty()
        && dump.globals.is_empty()
    {
        let detail = if dump.warnings.is_empty() {
            String::new()
        } else {
            format!("（{}）", dump.warnings.join("；"))
        };
        return Err(format!(
            "Postman 备份中没有可导入的集合、环境或全局变量{detail}"
        ));
    }
    Ok(dump)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_collection(name: &str, request_name: &str) -> Value {
        serde_json::json!({
            "info": {
                "name": name,
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "item": [
                {
                    "name": request_name,
                    "request": {
                        "method": "GET",
                        "url": "https://api.example.com/health",
                        "header": []
                    }
                }
            ]
        })
    }

    #[test]
    fn postman_dump_detection_and_parsing() {
        let dump_json = serde_json::json!({
            "info": { "_postman_id": "dump-1", "name": "Postman Dump" },
            "collections": [
                sample_collection("Users", "List users"),
                sample_collection("Orders", "List orders"),
                { "broken": true }
            ],
            "environments": [
                {
                    "name": "Staging",
                    "_postman_variable_scope": "environment",
                    "values": [
                        { "key": "base_url", "value": "https://staging.example.com", "type": "default", "enabled": true },
                        { "key": "token", "value": "s3cr3t", "type": "secret", "enabled": true }
                    ]
                }
            ],
            "globals": {
                "values": [
                    { "key": "tenant", "value": "acme", "type": "default", "enabled": true }
                ]
            }
        })
        .to_string();
        assert!(looks_like_postman_dump(&dump_json));
        let single_collection = sample_collection("Single", "One").to_string();
        assert!(!looks_like_postman_dump(&single_collection));
        assert!(!looks_like_postman_dump("not json"));

        let dump = parse_postman_dump(&dump_json).unwrap();
        assert_eq!(dump.collections.len(), 2);
        assert_eq!(dump.skipped_collections, 1);
        assert!(dump.warnings.iter().any(|w| w.contains("跳过第 3 个集合")));
        assert_eq!(dump.total_requests(), 2);
        assert_eq!(dump.environments.len(), 1);
        assert_eq!(dump.environments[0].name, "Staging");
        assert_eq!(dump.total_environment_variables(), 2);
        assert!(dump.environments[0].values[1].secret);
        assert_eq!(dump.globals.len(), 1);
        assert_eq!(dump.globals[0].name, "全局变量");
        assert_eq!(dump.total_global_variables(), 1);

        // arrays of globals are supported and merged.
        let array_dump = serde_json::json!({
            "environments": [],
            "globals": [
                { "values": [{ "key": "a", "value": "1", "enabled": true }] },
                { "values": [{ "key": "b", "value": "2", "enabled": false }] }
            ]
        })
        .to_string();
        let parsed = parse_postman_dump(&array_dump).unwrap();
        assert_eq!(parsed.globals.len(), 2);
        assert_eq!(parsed.total_global_variables(), 2);

        // Errors: not an object, missing arrays, all invalid.
        assert!(parse_postman_dump("[]").unwrap_err().contains("顶层"));
        assert!(parse_postman_dump("{}").unwrap_err().contains("缺少"));
        let empty_dump = serde_json::json!({
            "collections": [{ "broken": true }],
            "environments": [],
            "globals": {}
        })
        .to_string();
        let err = parse_postman_dump(&empty_dump).unwrap_err();
        assert!(err.contains("没有可导入"));
    }
}
