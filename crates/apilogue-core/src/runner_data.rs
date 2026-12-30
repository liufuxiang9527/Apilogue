//! Runner data files (RUN-03 / RUN-13): CSV and JSON row sets used for
//! collection runner iterations and exposed to scripts as `pm.iterationData`.
//!
//! UTF-8 (with or without BOM) and GBK / GB18030 are supported (non-UTF-8
//! bytes are decoded as GB18030); CSV follows RFC 4180 quoting rules (quoted
//! commas, escaped quotes, embedded newlines) and uses the first record as
//! column headers.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Maximum rows kept for collection-runner data files when streaming from disk
/// (`parse_runner_data_file`); the runner only schedules up to 200 iterations.
pub const RUNNER_DATA_MAX_ROWS: usize = 200;
const STREAM_CHUNK_BYTES: usize = 8192;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunnerData {
    pub columns: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
    /// True when a streamed file had more rows than `RUNNER_DATA_MAX_ROWS`.
    pub truncated: bool,
}

/// Stream a CSV/JSON data file from disk without loading the whole file into
/// memory. CSV files are decoded character-set incrementally (UTF-8 / BOM /
/// GB18030, detected from a 64 KiB sample) and parsed with the RFC 4180 state
/// machine, stopping after `RUNNER_DATA_MAX_ROWS` data rows (peeking one extra
/// record to set `truncated`). JSON files are parsed with the in-memory parser
/// and then capped to 200 rows.
pub fn parse_runner_data_file(file_name: &str, path: &Path) -> Result<RunnerData, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
    let mut sample = vec![0u8; 65536];
    let n = file
        .read(&mut sample)
        .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
    sample.truncate(n);
    let lower = file_name.to_ascii_lowercase();
    let is_json = if lower.ends_with(".json") {
        true
    } else if lower.ends_with(".csv") || lower.ends_with(".txt") {
        false
    } else {
        let trimmed = sample.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&sample);
        let start = trimmed
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .unwrap_or(trimmed.len());
        matches!(trimmed.get(start), Some(b'[') | Some(b'{'))
    };
    if is_json {
        file.seek(SeekFrom::Start(0))
            .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
        let mut data = parse_runner_data(file_name, &bytes)?;
        if data.rows.len() > RUNNER_DATA_MAX_ROWS {
            data.rows.truncate(RUNNER_DATA_MAX_ROWS);
            data.truncated = true;
        }
        return Ok(data);
    }

    // Sample-based encoding detection: valid UTF-8 (tolerating a split
    // multi-byte character at the sample boundary) → UTF-8; otherwise GB18030.
    let has_utf8_bom = sample.starts_with(&[0xEF, 0xBB, 0xBF]);
    let looks_utf8 = has_utf8_bom || match std::str::from_utf8(&sample) {
        Ok(_) => true,
        Err(err) => err.error_len().is_none(),
    };
    let encoding = if looks_utf8 {
        encoding_rs::UTF_8
    } else {
        encoding_rs::GB18030
    };
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
    let mut reader = BufReader::new(file);
    let mut decoder = encoding.new_decoder();
    let mut parser = CsvStreamParser::new();
    let mut chunk = [0u8; STREAM_CHUNK_BYTES];
    loop {
        let read = reader
            .read(&mut chunk)
            .map_err(|e| format!("无法读取数据文件 `{}`：{e}", path.display()))?;
        let last = read == 0;
        // `decode_to_string` writes into the string's spare capacity, so
        // reserve the maximum UTF-8 expansion for this chunk first.
        let mut text = String::with_capacity(read.saturating_mul(3) + 16);
        let (_, _, had_errors) = decoder.decode_to_string(&chunk[..read], &mut text, last);
        if had_errors {
            return Err(
                "数据文件编码无法识别：仅支持 UTF-8（含 BOM）与 GBK / GB18030".to_string(),
            );
        }
        if !parser.feed(&text)? {
            break;
        }
        if last {
            break;
        }
    }
    if !parser.truncated {
        parser.finish()?;
    }
    parser.into_data()
}

struct CsvStreamParser {
    columns: Option<Vec<String>>,
    rows: Vec<BTreeMap<String, String>>,
    truncated: bool,
    record: Vec<String>,
    field: String,
    in_quotes: bool,
    field_started: bool,
    pending_quote: bool,
    skip_lf: bool,
}

impl CsvStreamParser {
    fn new() -> Self {
        Self {
            columns: None,
            rows: Vec::new(),
            truncated: false,
            record: Vec::new(),
            field: String::new(),
            in_quotes: false,
            field_started: false,
            pending_quote: false,
            skip_lf: false,
        }
    }

    /// Feed decoded text; returns `false` once the row limit has been reached
    /// (caller stops reading the file).
    fn feed(&mut self, text: &str) -> Result<bool, String> {
        for c in text.chars() {
            let mut current = Some(c);
            while let Some(ch) = current.take() {
                if self.in_quotes {
                    if self.pending_quote {
                        if ch == '"' {
                            self.field.push('"');
                            self.pending_quote = false;
                        } else {
                            self.in_quotes = false;
                            self.pending_quote = false;
                            current = Some(ch);
                        }
                    } else if ch == '"' {
                        self.pending_quote = true;
                    } else {
                        self.field.push(ch);
                    }
                    continue;
                }
                if self.skip_lf {
                    self.skip_lf = false;
                    if ch == '\n' {
                        continue;
                    }
                }
                match ch {
                    '"' if self.field.is_empty() && !self.field_started => {
                        self.in_quotes = true;
                        self.field_started = true;
                    }
                    ',' => {
                        self.record.push(std::mem::take(&mut self.field));
                        self.field_started = false;
                    }
                    '\r' => {
                        if !self.finish_record()? {
                            return Ok(false);
                        }
                        self.skip_lf = true;
                    }
                    '\n' => {
                        if !self.finish_record()? {
                            return Ok(false);
                        }
                    }
                    other => {
                        self.field.push(other);
                        self.field_started = true;
                    }
                }
            }
        }
        Ok(true)
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.pending_quote {
            // A closing quote at EOF is valid.
            self.pending_quote = false;
            self.in_quotes = false;
        }
        if self.in_quotes {
            return Err("CSV 引号未闭合（存在未结束的 quoted field）".to_string());
        }
        if !self.field.is_empty() || !self.record.is_empty() || self.field_started {
            let record = self.take_record();
            self.push_record(record);
        }
        Ok(())
    }

    fn finish_record(&mut self) -> Result<bool, String> {
        let record = self.take_record();
        Ok(self.push_record(record))
    }

    fn take_record(&mut self) -> Vec<String> {
        self.record.push(std::mem::take(&mut self.field));
        self.field_started = false;
        std::mem::take(&mut self.record)
    }

    /// Returns `false` when the row limit is exceeded (truncated).
    fn push_record(&mut self, record: Vec<String>) -> bool {
        if self.columns.is_none() {
            self.columns = Some(build_columns(&record));
            return true;
        }
        if record.iter().all(|value| value.trim().is_empty()) {
            return true;
        }
        if self.rows.len() >= RUNNER_DATA_MAX_ROWS {
            self.truncated = true;
            return false;
        }
        let columns = self.columns.as_ref().expect("columns set");
        let mut row = BTreeMap::new();
        for (idx, column) in columns.iter().enumerate() {
            let value = record.get(idx).cloned().unwrap_or_default();
            row.insert(column.clone(), value);
        }
        self.rows.push(row);
        true
    }

    fn into_data(self) -> Result<RunnerData, String> {
        let Some(columns) = self.columns else {
            return Err("CSV 数据文件为空，缺少表头行".to_string());
        };
        if self.rows.is_empty() {
            return Err("数据文件没有数据行（CSV 仅有表头）".to_string());
        }
        Ok(RunnerData {
            columns,
            rows: self.rows,
            truncated: self.truncated,
        })
    }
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
    Ok(RunnerData {
        columns,
        rows,
        truncated: false,
    })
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

fn build_columns(header_record: &[String]) -> Vec<String> {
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
    columns
}

fn parse_csv_data(text: &str) -> Result<RunnerData, String> {
    let records = parse_csv_records(text)?;
    let mut iter = records.into_iter();
    let header_record = match iter.next() {
        Some(record) => record,
        None => return Err("CSV 数据文件为空，缺少表头行".to_string()),
    };
    let columns = build_columns(&header_record);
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
    Ok(RunnerData {
        columns,
        rows,
        truncated: false,
    })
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

    fn temp_data_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-runner-stream-{}-{}",
            std::process::id(),
            name
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn streams_large_csv_files_and_marks_truncated() {
        let path = temp_data_file("large.csv");
        let mut text = String::from("name,note\n");
        for i in 0..450 {
            text.push_str(&format!("user{i},note-{i}\n"));
        }
        std::fs::write(&path, text.as_bytes()).unwrap();
        let data = parse_runner_data_file("large.csv", &path).unwrap();
        assert!(data.truncated);
        assert_eq!(data.columns, vec!["name", "note"]);
        assert_eq!(data.rows.len(), RUNNER_DATA_MAX_ROWS);
        assert_eq!(data.rows[0].get("name").unwrap(), "user0");
        assert_eq!(data.rows[199].get("name").unwrap(), "user199");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());

        // Exactly 200 rows is not truncated.
        let exact = temp_data_file("exact.csv");
        let mut text = String::from("name\n");
        for i in 0..RUNNER_DATA_MAX_ROWS {
            text.push_str(&format!("u{i}\n"));
        }
        std::fs::write(&exact, text.as_bytes()).unwrap();
        let data = parse_runner_data_file("exact.csv", &exact).unwrap();
        assert_eq!(data.rows.len(), RUNNER_DATA_MAX_ROWS);
        assert!(!data.truncated);
        let _ = std::fs::remove_dir_all(exact.parent().unwrap());
    }

    #[test]
    fn streams_gbk_csv_across_chunks_with_quotes_and_newlines() {
        let path = temp_data_file("gbk.csv");
        let mut text = String::from("姓名,备注\r\n");
        for i in 0..150 {
            text.push_str(&format!(
                "\"用户{i}\",\"第一行 {i}\n第二行 \"\"引用\"\" 填充文字填充文字填充文字填充文字\"\r\n"
            ));
        }
        let (encoded, _, had_errors) = encoding_rs::GB18030.encode(&text);
        assert!(!had_errors);
        assert!(encoded.len() > STREAM_CHUNK_BYTES);
        std::fs::write(&path, encoded.as_ref()).unwrap();
        let data = parse_runner_data_file("gbk.csv", &path).unwrap();
        assert_eq!(data.columns, vec!["姓名", "备注"]);
        assert_eq!(data.rows.len(), 150);
        assert!(!data.truncated);
        assert_eq!(data.rows[0].get("姓名").unwrap(), "用户0");
        assert_eq!(
            data.rows[0].get("备注").unwrap(),
            "第一行 0\n第二行 \"引用\" 填充文字填充文字填充文字填充文字"
        );
        assert_eq!(data.rows[149].get("姓名").unwrap(), "用户149");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn streaming_json_caps_rows_and_unclosed_quotes_error() {
        let json_path = temp_data_file("rows.json");
        let items: Vec<String> = (0..250)
            .map(|i| format!("{{\"name\":\"u{i}\"}}"))
            .collect();
        std::fs::write(&json_path, format!("[{}]", items.join(","))).unwrap();
        let data = parse_runner_data_file("rows.json", &json_path).unwrap();
        assert_eq!(data.rows.len(), RUNNER_DATA_MAX_ROWS);
        assert!(data.truncated);
        let _ = std::fs::remove_dir_all(json_path.parent().unwrap());

        let bad_path = temp_data_file("bad.csv");
        std::fs::write(&bad_path, b"a,b\n\"unterminated,1\n").unwrap();
        let err = parse_runner_data_file("bad.csv", &bad_path).unwrap_err();
        assert!(err.contains("引号未闭合"), "{err}");
        let _ = std::fs::remove_dir_all(bad_path.parent().unwrap());
    }
}
