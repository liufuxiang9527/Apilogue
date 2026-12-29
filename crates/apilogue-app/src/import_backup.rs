//! IO-05: load a Postman "Export Data" backup JSON file, or scan a local
//! Postman data directory (`backup/`, `storage/`, root JSON files) for backup
//! dumps and individual collection / environment files.

use apilogue_core::{
    looks_like_postman_dump, parse_postman_collection, parse_postman_dump,
    parse_postman_environment, PostmanCollection, PostmanDump,
};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Upper bound for a single JSON file read while importing a Postman backup.
pub const POSTMAN_BACKUP_MAX_BYTES: u64 = 50 * 1024 * 1024;
const MAX_SCAN_FILES: usize = 200;

fn read_utf8_limited(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path)
        .map_err(|err| format!("无法读取 `{}`：{err}", path.display()))?;
    if meta.len() > POSTMAN_BACKUP_MAX_BYTES {
        return Err(format!(
            "文件 `{}` 过大（{} 字节，上限 {} MB）",
            path.display(),
            meta.len(),
            POSTMAN_BACKUP_MAX_BYTES / (1024 * 1024)
        ));
    }
    std::fs::read_to_string(path).map_err(|err| format!("无法读取 `{}`：{err}", path.display()))
}

fn push_json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_SCAN_FILES {
            return;
        }
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file()
            && path
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
        {
            if meta.len() <= POSTMAN_BACKUP_MAX_BYTES {
                out.push(path);
            }
        }
    }
}

/// Collect candidate JSON files from a Postman data directory: root files,
/// plus the `backup/` and `storage/` subdirectories (Postman keeps data dumps
/// and workspace storage there). Newest files come first.
pub fn collect_postman_backup_candidates(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    push_json_files(dir, &mut files);
    for sub in ["backup", "storage", "collections", "environments"] {
        let sub_dir = dir.join(sub);
        if sub_dir.is_dir() {
            push_json_files(&sub_dir, &mut files);
        }
    }
    // Nested one extra level inside `storage/` (Postman versions differ).
    let storage = dir.join("storage");
    if storage.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&storage) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    push_json_files(&path, &mut files);
                }
            }
        }
    }
    files.sort_by(|a, b| {
        let ma = std::fs::metadata(a)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mb = std::fs::metadata(b)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        mb.cmp(&ma)
    });
    files.truncate(MAX_SCAN_FILES);
    files
}

/// IO-05: load collections / environments / globals from a backup JSON file
/// or from a local Postman data directory. Directory scans merge every data
/// dump they find; when no dump exists they fall back to individual collection
/// and environment JSON files.
pub fn load_postman_backup(path: &Path) -> Result<PostmanDump, String> {
    if path.as_os_str().is_empty() {
        return Err("请填写 Postman 备份 JSON 文件或数据目录路径".into());
    }
    if !path.exists() {
        return Err(format!("路径不存在：`{}`", path.display()));
    }
    if path.is_file() {
        let text = read_utf8_limited(path)?;
        return match parse_postman_dump(&text) {
            Ok(dump) => Ok(dump),
            Err(err) => {
                if apilogue_core::looks_like_curl_command(&text) {
                    Err(format!("{err}（该文件看起来是 cURL 命令，不是 Postman 备份）"))
                } else if parse_postman_collection(&text).is_ok() {
                    Err(format!(
                        "{err}（该文件是单个 Postman Collection，请切换到「Postman Collection」标签导入）"
                    ))
                } else if parse_postman_environment(&text).is_ok() {
                    Err(format!(
                        "{err}（该文件是单个环境 / 全局变量文件，请使用环境页的「导入 Postman」）"
                    ))
                } else {
                    Err(err)
                }
            }
        };
    }
    if !path.is_dir() {
        return Err(format!("路径既不是文件也不是目录：`{}`", path.display()));
    }
    let candidates = collect_postman_backup_candidates(path);
    if candidates.is_empty() {
        return Err(format!(
            "在目录 `{}` 中未找到可扫描的 JSON 文件（已查找根目录 *.json 与 backup/、storage/ 子目录）",
            path.display()
        ));
    }
    let mut merged = PostmanDump::default();
    let mut dump_files = 0usize;
    let mut unparsed = 0usize;
    for file in &candidates {
        let Ok(text) = read_utf8_limited(file) else {
            unparsed += 1;
            continue;
        };
        if !looks_like_postman_dump(&text) {
            continue;
        }
        match parse_postman_dump(&text) {
            Ok(dump) => {
                let label = file
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| file.display().to_string());
                merged.merge(dump, &label);
                dump_files += 1;
            }
            Err(_) => unparsed += 1,
        }
    }
    if dump_files == 0 {
        // Fall back to individual collection / environment JSON files.
        for file in &candidates {
            let Ok(text) = read_utf8_limited(file) else {
                unparsed += 1;
                continue;
            };
            if looks_like_postman_dump(&text) {
                continue;
            }
            if let Ok(collection) = parse_postman_collection(&text) {
                let has_item = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|value| value.get("item").map(|item| item.is_array()))
                    .unwrap_or(false);
                if has_item {
                    let mut collection = collection;
                    if collection.name.trim().is_empty() {
                        collection.name = file
                            .file_stem()
                            .map(|stem| stem.to_string_lossy().to_string())
                            .unwrap_or_else(|| "导入集合".to_string());
                    }
                    merged.collections.push(collection);
                    continue;
                }
            }
            if text.contains("\"values\"") {
                if let Ok(env) = parse_postman_environment(&text) {
                    if env.scope.eq_ignore_ascii_case("globals") {
                        merged.globals.push(env);
                    } else {
                        merged.environments.push(env);
                    }
                } else {
                    unparsed += 1;
                }
            }
        }
    }
    if merged.collections.is_empty() && merged.environments.is_empty() && merged.globals.is_empty()
    {
        return Err(format!(
            "在目录 `{}` 中未找到可导入的 Postman 备份、集合或环境 JSON（扫描 {} 个 JSON 文件，跳过 {} 个）",
            path.display(),
            candidates.len(),
            unparsed
        ));
    }
    if merged.warnings.is_empty() && unparsed > 0 {
        merged
            .warnings
            .push(format!("目录扫描时跳过 {unparsed} 个无法解析或非 Postman 的 JSON 文件"));
    }
    Ok(merged)
}

/// Build a flattened preview collection from a backup dump so the existing
/// import preview (request list / compatibility scan / statistics) can render
/// every collection in the backup in one view.
pub fn synthetic_preview_collection(dump: &PostmanDump, source_name: &str) -> PostmanCollection {
    let mut collection = PostmanCollection::default();
    collection.name = source_name.to_string();
    collection.schema = "Postman Data Dump".into();
    collection.description = format!(
        "Postman 数据备份：{} 个集合 · {} 个环境 · {} 个全局变量块（共 {} 个请求）",
        dump.collections.len(),
        dump.environments.len(),
        dump.globals.len(),
        dump.total_requests()
    );
    collection.folders = dump.collections.iter().map(|c| c.folders).sum();
    for col in &dump.collections {
        collection.requests.extend(col.requests.iter().cloned());
        for variable in &col.variables {
            if !collection.variables.iter().any(|v| v.key == variable.key) {
                collection.variables.push(variable.clone());
            }
        }
    }
    collection.warnings.extend(dump.warnings.iter().cloned());
    collection
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_dump() -> String {
        serde_json::json!({
            "info": { "_postman_id": "dump-1", "name": "Postman Dump" },
            "collections": [
                {
                    "info": {
                        "name": "Users",
                        "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
                    },
                    "item": [
                        { "name": "List users", "request": { "method": "GET", "url": "https://api.example.com/users", "header": [] } },
                        { "name": "Create user", "request": { "method": "POST", "url": "https://api.example.com/users", "header": [] } }
                    ],
                    "variable": [ { "key": "base", "value": "https://api.example.com" } ]
                },
                {
                    "info": {
                        "name": "Orders",
                        "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
                    },
                    "item": [
                        { "name": "List orders", "request": { "method": "GET", "url": "https://api.example.com/orders", "header": [] } }
                    ]
                }
            ],
            "environments": [
                {
                    "name": "Staging",
                    "_postman_variable_scope": "environment",
                    "values": [ { "key": "base_url", "value": "https://staging.example.com", "type": "default", "enabled": true } ]
                }
            ],
            "globals": {
                "values": [ { "key": "tenant", "value": "acme", "type": "default", "enabled": true } ]
            }
        })
        .to_string()
    }

    #[test]
    fn postman_backup_file_and_directory_are_loaded() {
        let base = std::env::temp_dir().join(format!(
            "apilogue-postman-dump-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        let backup_dir = base.join("postman").join("backup");
        std::fs::create_dir_all(&backup_dir).unwrap();
        let dump_path = backup_dir.join("backup-2026-01-01.json");
        std::fs::write(&dump_path, sample_dump()).unwrap();
        // Unrelated JSON files in the scanned area are ignored.
        std::fs::write(base.join("postman").join("settings.json"), r#"{"theme":"dark"}"#).unwrap();

        // Single file path.
        let dump = load_postman_backup(&dump_path).unwrap();
        assert_eq!(dump.collections.len(), 2);
        assert_eq!(dump.total_requests(), 3);
        assert_eq!(dump.environments.len(), 1);
        assert_eq!(dump.globals.len(), 1);

        // Directory path scans backup/ and merges dumps.
        let dump = load_postman_backup(&base.join("postman")).unwrap();
        assert_eq!(dump.collections.len(), 2);
        assert_eq!(dump.total_requests(), 3);
        assert_eq!(dump.environments.len(), 1);
        assert_eq!(dump.total_environment_variables(), 1);
        assert_eq!(dump.total_global_variables(), 1);
        let synthetic = synthetic_preview_collection(&dump, "postman");
        assert_eq!(synthetic.name, "postman");
        assert_eq!(synthetic.requests.len(), 3);
        assert_eq!(synthetic.variables.len(), 1);

        // Directory without a dump falls back to individual collection JSON.
        let plain = base.join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        let single = serde_json::json!({
            "info": { "name": "Single", "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json" },
            "item": [ { "name": "Ping", "request": { "method": "GET", "url": "https://example.com/ping", "header": [] } } ]
        })
        .to_string();
        std::fs::write(plain.join("single.postman_collection.json"), single).unwrap();
        let fallback = load_postman_backup(&plain).unwrap();
        assert_eq!(fallback.collections.len(), 1);
        assert_eq!(fallback.collections[0].name, "Single");

        // Missing path and empty directory produce readable errors.
        let missing = load_postman_backup(&base.join("nope"));
        assert!(missing.unwrap_err().contains("路径不存在"));
        let empty_dir = base.join("empty");
        std::fs::create_dir_all(&empty_dir).unwrap();
        let err = load_postman_backup(&empty_dir).unwrap_err();
        assert!(err.contains("未找到"), "unexpected error: {err}");

        // A single collection passed as a backup file points at the right tab.
        let err = load_postman_backup(&plain.join("single.postman_collection.json")).unwrap_err();
        assert!(err.contains("Postman Collection"), "unexpected error: {err}");
        let _ = std::fs::remove_dir_all(&base);
    }
}
