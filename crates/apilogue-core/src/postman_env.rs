//! Postman Environment JSON import / export (IO-04).
//!
//! Postman environment files are JSON documents shaped like:
//!
//! ```json
//! {
//!   "name": "开发环境",
//!   "values": [
//!     { "key": "base_url", "value": "https://api.example.com", "type": "default", "enabled": true },
//!     { "key": "token", "value": "secret", "type": "secret", "enabled": true }
//!   ],
//!   "_postman_variable_scope": "environment"
//! }
//! ```
//!
//! Parsing is tolerant of older exports (`disabled: true` instead of
//! `enabled: false`), missing `type`/`enabled` fields, and non-string scalar
//! values; invalid entries are skipped and counted.

use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanEnvironment {
    pub name: String,
    /// `environment` (default) or `globals`.
    pub scope: String,
    pub values: Vec<PostmanEnvValue>,
    /// Number of invalid entries skipped while parsing.
    pub skipped: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostmanEnvValue {
    pub key: String,
    pub value: String,
    /// Postman variable type is `secret` (exported as hidden input).
    pub secret: bool,
    pub enabled: bool,
}

/// Parse a Postman Environment JSON document.
pub fn parse_postman_environment(json: &str) -> Result<PostmanEnvironment, String> {
    let root: Value =
        serde_json::from_str(json).map_err(|e| format!("JSON 解析失败：{e}"))?;
    let obj = root
        .as_object()
        .ok_or_else(|| "不是有效的 Postman Environment 文件：顶层应为 JSON 对象".to_string())?;
    let entries = obj
        .get("values")
        .and_then(Value::as_array)
        .ok_or_else(|| "不是有效的 Postman Environment 文件：缺少 values 数组".to_string())?;

    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("导入的环境")
        .to_string();
    let scope = obj
        .get("_postman_variable_scope")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("environment")
        .to_string();

    let mut values = Vec::new();
    let mut skipped = 0usize;
    for entry in entries {
        let Some(item) = entry.as_object() else {
            skipped += 1;
            continue;
        };
        let key = item
            .get("key")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if key.is_empty() {
            skipped += 1;
            continue;
        }
        let value = match item.get("value") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::Bool(b)) => b.to_string(),
            Some(Value::Null) | None => String::new(),
            Some(other) => other.to_string(),
        };
        let secret = item
            .get("type")
            .and_then(Value::as_str)
            .map(|t| t.eq_ignore_ascii_case("secret"))
            .unwrap_or(false);
        let enabled = match item.get("enabled").and_then(Value::as_bool) {
            Some(enabled) => enabled,
            None => !item
                .get("disabled")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        };
        values.push(PostmanEnvValue {
            key,
            value,
            secret,
            enabled,
        });
    }

    Ok(PostmanEnvironment {
        name,
        scope,
        values,
        skipped,
    })
}

/// Serialize an environment as a Postman Environment JSON document (pretty).
pub fn export_postman_environment(environment: &PostmanEnvironment) -> String {
    let name = if environment.name.trim().is_empty() {
        "Apilogue 环境"
    } else {
        environment.name.trim()
    };
    let scope = if environment.scope.trim().is_empty() {
        "environment"
    } else {
        environment.scope.trim()
    };
    let values: Vec<Value> = environment
        .values
        .iter()
        .map(|v| {
            json!({
                "key": v.key,
                "value": v.value,
                "type": if v.secret { "secret" } else { "default" },
                "enabled": v.enabled
            })
        })
        .collect();
    let root = json!({
        "name": name,
        "values": values,
        "_postman_variable_scope": scope,
        "_postman_exported_using": "Apilogue"
    });
    // AUTO-06: stable pretty JSON with one trailing newline (Git-friendly diff).
    format!(
        "{}\n",
        serde_json::to_string_pretty(&root).unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_standard_postman_environment_with_secret_and_disabled_entries() {
        let doc = json!({
            "id": "env-123",
            "name": "Staging",
            "values": [
                { "key": "base_url", "value": "https://staging.example.com", "type": "default", "enabled": true },
                { "key": "token", "value": "s3cret", "type": "secret", "enabled": true },
                { "key": "off", "value": "x", "type": "default", "enabled": false },
                { "key": "old_disabled", "value": "y", "disabled": true },
                { "key": "num", "value": 42, "type": "default", "enabled": true },
                { "key": "  ", "value": "skip" },
                "not-an-object"
            ],
            "_postman_variable_scope": "environment"
        });
        let env = parse_postman_environment(&doc.to_string()).unwrap();
        assert_eq!(env.name, "Staging");
        assert_eq!(env.scope, "environment");
        assert_eq!(env.skipped, 2);
        assert_eq!(env.values.len(), 5);
        assert_eq!(env.values[0].key, "base_url");
        assert!(env.values[0].enabled && !env.values[0].secret);
        assert_eq!(env.values[1].value, "s3cret");
        assert!(env.values[1].secret);
        assert!(!env.values[2].enabled);
        assert!(!env.values[3].enabled);
        assert_eq!(env.values[4].value, "42");
    }

    #[test]
    fn export_postman_environment_roundtrips_name_scope_values_and_flags() {
        let env = PostmanEnvironment {
            name: "开发环境".into(),
            scope: "environment".into(),
            values: vec![
                PostmanEnvValue {
                    key: "base_url".into(),
                    value: "http://127.0.0.1:8791".into(),
                    secret: false,
                    enabled: true,
                },
                PostmanEnvValue {
                    key: "token".into(),
                    value: "a \"quoted\" token\nline2".into(),
                    secret: true,
                    enabled: true,
                },
                PostmanEnvValue {
                    key: "disabled_key".into(),
                    value: String::new(),
                    secret: false,
                    enabled: false,
                },
            ],
            skipped: 0,
        };
        let text = export_postman_environment(&env);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["_postman_variable_scope"], "environment");
        assert_eq!(root["values"][1]["type"], "secret");
        assert_eq!(root["values"][2]["enabled"], false);
        let parsed = parse_postman_environment(&text).unwrap();
        assert_eq!(parsed, env);
    }

    #[test]
    fn export_global_scope_and_empty_name_fallbacks() {
        let env = PostmanEnvironment {
            name: "  ".into(),
            scope: "globals".into(),
            values: Vec::new(),
            skipped: 0,
        };
        let text = export_postman_environment(&env);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["name"], "Apilogue 环境");
        assert_eq!(root["_postman_variable_scope"], "globals");
        let parsed = parse_postman_environment(&text).unwrap();
        assert_eq!(parsed.scope, "globals");
    }

    #[test]
    fn reports_clear_errors_for_invalid_environment_files() {
        assert!(parse_postman_environment("{ not json")
            .unwrap_err()
            .contains("JSON 解析失败"));
        assert!(parse_postman_environment("[]")
            .unwrap_err()
            .contains("顶层应为 JSON 对象"));
        assert!(parse_postman_environment(r#"{"name":"x"}"#)
            .unwrap_err()
            .contains("缺少 values 数组"));
        assert!(parse_postman_environment(r#"{"values":[{"key":"a","value":"1"}]}"#)
            .is_ok());
    }
}
