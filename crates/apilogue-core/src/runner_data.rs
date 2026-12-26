//! Runner data files (RUN-03 / RUN-13): CSV and JSON row sets used for
//! collection runner iterations and exposed to scripts as `pm.iterationData`.
//!
//! UTF-8 (with or without BOM) and GBK / GB18030 are supported (non-UTF-8
//! bytes are decoded as GB18030); CSV follows RFC 4180 quoting rules (quoted
//! commas, escaped quotes, embedded newlines) and uses the first record as
//! column headers.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunnerData {
    pub columns: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
}

/// Parse a CSV / JSON data file. `file_name` decides JSON vs CSV primarily by
/// extension, falling back to content sniffing.
pub fn parse_runner_data(file_name: &str, bytes: &[u8]) -> Result<RunnerData, String> {
    let text = decode_runner_bytes(bytes)?;
    let lower = file_name.to_ascii_lowercase();
    let trimmed = text.trim_start();
    let is_json = if lower.ends_with(".json") {
        true
    } else if lower.ends_with(".csv") || lower.ends_with(".txt") {
        false
    } else {
        trimmed.starts_with('[') || trimmed.starts_with('{')
    };
    if is_json {
        parse_json_data(&text)
    } else {
        parse_csv_data(&text)
    }
}

/// Decode UTF-8 (with optional BOM); fall back to GBK / GB18030 for legacy
/// Chinese CSV / JSON files.
fn decode_runner_bytes(bytes: &[u8]) -> Result<String, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(text.to_string());
    }
    let (decoded, _, had_errors) = encoding_rs::GB18030.decode(bytes);
    if had_errors || decoded.contains('\u{FFFD}') {
        return Err(
            "数据文件编码无法识别：仅支持 UTF-8（含 BOM）与 GBK / GB18030".to_string(),
        );
    }
    Ok(decoded.into_owned())
}

fn parse_json_data(text: &str) -> Result<RunnerData, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("JSON 数据文件解析失败：{e}"))?;
    let items = match &value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(obj) => {
            if let Some(serde_json::Value::Array(items)) = obj.get("data") {
                items
            } else {
                return Err("JSON 数据文件必须是对象数组，例如 [{\"name\":\"alice\"}]".to_string());
            }
        }
        _ => return Err("JSON 数据文件必须是对象数组，例如 [{\"name\":\"alice\"}]".to_string()),
    };
    if items.is_empty() {
        return Err("数据文件没有数据行".to_string());
    }
    let mut columns: Vec<String> = Vec::new();
    let mut rows: Vec<BTreeMap<String, String>> = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            return Err(format!(
                "JSON 数据文件第 {} 行不是对象，无法作为迭代数据",
                idx + 1
            ));
        };
        let mut row = BTreeMap::new();
        for (key, value) in obj {
            if key.trim().is_empty() {
                continue;
            }
            if !columns.iter().any(|c| c == key) {
                columns.push(key.clone());
            }
            row.insert(key.clone(), json_value_to_string(value));
        }
        rows.push(row);
    }
    if columns.is_empty() {
        return Err("JSON 数据文件没有可用字段".to_string());
    }
    Ok(RunnerData { columns, rows })
}

fn json_value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

fn parse_csv_data(text: &str) -> Result<RunnerData, String> {
    let records = parse_csv_records(text)?;
    let mut iter = records.into_iter();
    let header_record = match iter.next() {
        Some(record) => record,
        None => return Err("CSV 数据文件为空，缺少表头行".to_string()),
    };
    let mut columns: Vec<String> = Vec::with_capacity(header_record.len());
    for (idx, raw) in header_record.iter().enumerate() {
        let base = raw.trim();
        let base = if base.is_empty() {
            format!("column_{}", idx + 1)
        } else {
            base.to_string()
        };
        let mut name = base.clone();
        let mut suffix = 2;
        while columns.iter().any(|c| c == &name) {
            name = format!("{base}_{suffix}");
            suffix += 1;
        }
        columns.push(name);
    }
    if columns.iter().all(|c| c.starts_with("column_")) && columns.is_empty() {
        return Err("CSV 缺少表头行".to_string());
    }
    let mut rows: Vec<BTreeMap<String, String>> = Vec::new();
    for record in iter {
        if record.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let mut row = BTreeMap::new();
        for (idx, column) in columns.iter().enumerate() {
            let value = record.get(idx).cloned().unwrap_or_default();
            row.insert(column.clone(), value);
        }
        rows.push(row);
    }
    if rows.is_empty() {
        return Err("数据文件没有数据行（CSV 仅有表头）".to_string());
    }
    Ok(RunnerData { columns, rows })
}

/// RFC 4180 style CSV tokenizer returning raw records.
fn parse_csv_records(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !field_started => {
                in_quotes = true;
                field_started = true;
            }
            ',' => {
                record.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                record.push(std::mem::take(&mut field));
                field_started = false;
                records.push(std::mem::take(&mut record));
            }
            '\n' => {
                record.push(std::mem::take(&mut field));
                field_started = false;
                records.push(std::mem::take(&mut record));
            }
            other => {
                field.push(other);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err("CSV 引号未闭合（存在未结束的 quoted field）".to_string());
    }
    if !field.is_empty() || !record.is_empty() || field_started {
        record.push(field);
        records.push(record);
    }
    Ok(records)
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_csv_with_bom_and_crlf() {
        let bytes = b"\xEF\xBB\xBFname,email,age\r\nalice,alice@example.com,30\r\nbob,bob@example.com,25\r\n";
        let data = parse_runner_data("users.csv", bytes).unwrap();
        assert_eq!(data.columns, vec!["name", "email", "age"]);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0].get("name").map(String::as_str), Some("alice"));
        assert_eq!(data.rows[1].get("age").map(String::as_str), Some("25"));
    }

    #[test]
    fn parses_quoted_csv_fields_commas_quotes_and_newlines() {
        let csv = "name,note,empty\n\"Lin, Zhixia\",\"says \"\"hi\"\"\",\n\"multi\nline\",plain,\n";
        let data = parse_runner_data("rows.csv", csv.as_bytes()).unwrap();
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0].get("name").unwrap(), "Lin, Zhixia");
        assert_eq!(data.rows[0].get("note").unwrap(), "says \"hi\"");
        assert_eq!(data.rows[0].get("empty").unwrap(), "");
        assert_eq!(data.rows[1].get("name").unwrap(), "multi\nline");
    }

    #[test]
    fn csv_headers_are_trimmed_deduplicated_and_filled() {
        let csv = " name ,,name\nA,B,C\n";
        let data = parse_runner_data("dupe.csv", csv.as_bytes()).unwrap();
        assert_eq!(data.columns, vec!["name", "column_2", "name_2"]);
        assert_eq!(data.rows[0].get("name").unwrap(), "A");
        assert_eq!(data.rows[0].get("column_2").unwrap(), "B");
        assert_eq!(data.rows[0].get("name_2").unwrap(), "C");
    }

    #[test]
    fn csv_rows_with_missing_or_extra_columns_are_padded_or_truncated() {
        let csv = "a,b\n1\n1,2,3\n";
        let data = parse_runner_data("pad.csv", csv.as_bytes()).unwrap();
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0].get("b").unwrap(), "");
        assert_eq!(data.rows[1].get("b").unwrap(), "2");
        assert!(!data.rows[1].contains_key("column_3"));
    }

    #[test]
    fn parses_json_array_of_objects_with_scalar_values() {
        let json = r#"[
            {"name":"alice","age":30,"vip":true,"nick":null,"tags":["a","b"]},
            {"name":"bob","email":"bob@example.com","age":25}
        ]"#;
        let data = parse_runner_data("users.json", json.as_bytes()).unwrap();
        assert_eq!(data.rows.len(), 2);
        for expected in ["name", "age", "vip", "nick", "tags", "email"] {
            assert!(
                data.columns.iter().any(|c| c == expected),
                "missing column {expected}: {:?}",
                data.columns
            );
        }
        assert_eq!(data.columns.len(), 6);
        assert_eq!(data.rows[0].get("age").unwrap(), "30");
        assert_eq!(data.rows[0].get("vip").unwrap(), "true");
        assert_eq!(data.rows[0].get("nick").unwrap(), "");
        assert_eq!(data.rows[0].get("tags").unwrap(), "[\"a\",\"b\"]");
        assert_eq!(data.rows[1].get("email").unwrap(), "bob@example.com");
    }

    #[test]
    fn accepts_json_with_data_wrapper_and_missing_extension_sniffing() {
        let wrapped = r#"{"data":[{"x":"1"}]}"#;
        let data = parse_runner_data("rows.json", wrapped.as_bytes()).unwrap();
        assert_eq!(data.rows.len(), 1);
        assert_eq!(data.rows[0].get("x").unwrap(), "1");

        let sniffed = r#"[{"k":"v"}]"#;
        let data = parse_runner_data("noext", sniffed.as_bytes()).unwrap();
        assert_eq!(data.rows[0].get("k").unwrap(), "v");
    }

    #[test]
    fn reports_clear_errors_for_invalid_files() {
        assert!(parse_runner_data("a.csv", b"name,age\n").unwrap_err().contains("没有数据行"));
        assert!(parse_runner_data("a.csv", b"").unwrap_err().contains("缺少表头"));
        assert!(parse_runner_data("a.csv", b"a,b\n\"oops,1\n").unwrap_err().contains("引号未闭合"));
        assert!(parse_runner_data("a.json", b"{}").unwrap_err().contains("对象数组"));
        assert!(parse_runner_data("a.json", b"[]").unwrap_err().contains("没有数据行"));
        assert!(parse_runner_data("a.json", b"[1,2]").unwrap_err().contains("不是对象"));
        assert!(parse_runner_data("a.json", b"{bad").unwrap_err().contains("解析失败"));
    }

    #[test]
    fn decodes_gbk_csv_and_json_data_files() {
        let (csv_bytes, _, _) = encoding_rs::GBK.encode("姓名,年龄\n张三,30\n李四,25\n");
        let data = parse_runner_data("users.csv", csv_bytes.as_ref()).unwrap();
        assert_eq!(data.columns, vec!["姓名".to_string(), "年龄".to_string()]);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.rows[0].get("姓名").unwrap(), "张三");
        assert_eq!(data.rows[0].get("年龄").unwrap(), "30");
        assert_eq!(data.rows[1].get("姓名").unwrap(), "李四");

        let (json_bytes, _, _) =
            encoding_rs::GBK.encode(r#"[{"name":"王五","city":"北京"}]"#);
        let data = parse_runner_data("rows.json", json_bytes.as_ref()).unwrap();
        assert_eq!(data.rows[0].get("name").unwrap(), "王五");
        assert_eq!(data.rows[0].get("city").unwrap(), "北京");
    }

    #[test]
    fn json_fields_with_empty_header_objects_are_rejected() {
        let json = r#"[{"": "x"}]"#;
        assert!(parse_runner_data("a.json", json.as_bytes()).unwrap_err().contains("没有可用字段"));
    }
}
