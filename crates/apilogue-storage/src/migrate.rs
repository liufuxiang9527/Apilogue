//! DATA-02 / UPD-19: state schema versioning, migrations, pre-migration
//! backups and one-shot notices.

use crate::{
    stable_pretty_json, AutoBackupData, CleanupPolicyData, WebSocketSettingsData,
    STATE_SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MIGRATION_NOTICE_FILE: &str = "migration-notice.json";
pub const MIGRATION_BACKUP_DIR: &str = "backups";
pub const MIGRATION_LOG_FILE: &str = "migration.log";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MigrationNotice {
    pub from_version: u32,
    pub to_version: u32,
    /// `migrated` | `failed` | `future`.
    pub status: String,
    pub backup_path: Option<String>,
    pub notes: Vec<String>,
    pub error: Option<String>,
    pub timestamp_ms: u64,
}

impl Default for MigrationNotice {
    fn default() -> Self {
        Self {
            from_version: 0,
            to_version: STATE_SCHEMA_VERSION,
            status: String::new(),
            backup_path: None,
            notes: Vec::new(),
            error: None,
            timestamp_ms: 0,
        }
    }
}

impl MigrationNotice {
    pub fn is_migrated(&self) -> bool {
        self.status == "migrated"
    }

    pub fn is_failed(&self) -> bool {
        self.status == "failed"
    }

    pub fn is_future(&self) -> bool {
        self.status == "future"
    }

    pub fn backup_file_name(&self) -> Option<String> {
        self.backup_path.as_deref().and_then(|path| {
            Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
    }
}

pub fn migration_notice_path(dir: &Path) -> PathBuf {
    dir.join(MIGRATION_NOTICE_FILE)
}

/// Read and remove the pending migration notice (one-shot, like crash.pending).
pub fn take_migration_notice(dir: &Path) -> Option<MigrationNotice> {
    let path = migration_notice_path(dir);
    let text = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    serde_json::from_str(&text).ok()
}

pub(crate) fn write_migration_notice(dir: &Path, notice: &MigrationNotice) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(text) = serde_json::to_string_pretty(notice) {
        let _ = crate::atomic_write(&migration_notice_path(dir), format!("{text}\n").as_bytes());
    }
}

pub(crate) fn append_migration_log(dir: &Path, notice: &MigrationNotice) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(MIGRATION_LOG_FILE))
    {
        let detail = notice
            .error
            .clone()
            .or_else(|| notice.backup_path.clone())
            .unwrap_or_default();
        let _ = writeln!(
            file,
            "{} v{} -> v{} {} {}",
            notice.timestamp_ms, notice.from_version, notice.to_version, notice.status, detail
        );
    }
}

/// Back up the raw pre-migration `state.json` into `backups/`.
pub(crate) fn backup_pre_migration_state(
    dir: &Path,
    from: u32,
    to: u32,
    raw: &str,
    now_ms: u64,
) -> Result<PathBuf, String> {
    let backup_dir = dir.join(MIGRATION_BACKUP_DIR);
    fs::create_dir_all(&backup_dir)
        .map_err(|err| format!("无法创建备份目录 {}：{err}", backup_dir.display()))?;
    let base = format!("state-pre-migration-v{from}-to-v{to}-{now_ms}");
    let mut path = backup_dir.join(format!("{base}.json"));
    let mut suffix = 2;
    while path.exists() {
        path = backup_dir.join(format!("{base}-{suffix}.json"));
        suffix += 1;
    }
    crate::atomic_write(&path, raw.as_bytes())
        .map_err(|err| format!("无法写入迁移备份 {}：{err}", path.display()))?;
    Ok(path)
}

/// Apply the ordered migration chain on a JSON state document.
pub(crate) fn migrate_state_value(
    value: &mut Value,
    from_version: u32,
) -> Result<(u32, Vec<String>), String> {
    let mut version = from_version;
    let mut notes = Vec::new();
    while version < STATE_SCHEMA_VERSION {
        match version {
            0 => migrate_v0_to_v1(value, &mut notes)?,
            1 => migrate_v1_to_v2(value, &mut notes)?,
            other => {
                return Err(format!("没有从 v{other} 出发的数据迁移步骤"));
            }
        }
        version += 1;
    }
    if let Some(obj) = value.as_object_mut() {
        obj.insert("schema_version".into(), json!(STATE_SCHEMA_VERSION));
    }
    Ok((STATE_SCHEMA_VERSION, notes))
}

fn migrate_v0_to_v1(value: &mut Value, notes: &mut Vec<String>) -> Result<(), String> {
    if !value.is_object() {
        return Err("状态文件顶层不是 JSON 对象".into());
    }
    notes.push("无版本号状态文件按 v1 处理".into());
    Ok(())
}

fn normalized_theme_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "dark" | "midnight" => Some("midnight"),
        "light" | "daylight" => Some("daylight"),
        "high_contrast" | "high-contrast" | "contrast" => Some("high_contrast"),
        "warm" | "warm_paper" | "warm-paper" => Some("warm"),
        "oled" | "oled_black" | "oled-black" => Some("oled"),
        _ => None,
    }
}

fn migrate_v1_to_v2(value: &mut Value, notes: &mut Vec<String>) -> Result<(), String> {
    let Some(obj) = value.as_object_mut() else {
        return Err("状态文件顶层不是 JSON 对象".into());
    };
    // Theme aliases / follow-system legacy value.
    if let Some(theme_value) = obj.get("theme").cloned() {
        let raw = theme_value.as_str().unwrap_or("").trim();
        let lower = raw.to_ascii_lowercase();
        if matches!(lower.as_str(), "system" | "auto") {
            obj.insert("follow_system_theme".into(), json!(true));
            obj.insert("theme".into(), json!("midnight"));
            notes.push("跟随系统主题已转换为 midnight + follow_system_theme=true".into());
        } else if let Some(normalized) = normalized_theme_id(raw) {
            if normalized != raw {
                notes.push(format!("主题 `{raw}` 已规范化为 `{normalized}`"));
                obj.insert("theme".into(), json!(normalized));
            }
        } else {
            notes.push(format!("未知主题 `{raw}` 已回退为 midnight"));
            obj.insert("theme".into(), json!("midnight"));
        }
    }
    // Update channel normalization.
    if let Some(channel_value) = obj.get("update_channel").cloned() {
        let raw = channel_value.as_str().unwrap_or("").trim().to_ascii_lowercase();
        let normalized = match raw.as_str() {
            "beta" => "beta",
            "nightly" => "nightly",
            _ => "stable",
        };
        if raw != normalized {
            notes.push(format!("更新通道 `{raw}` 已规范化为 `{normalized}`"));
            obj.insert("update_channel".into(), json!(normalized));
        }
    }
    // Update interval clamp.
    if let Some(update) = obj.get_mut("update").and_then(Value::as_object_mut) {
        if let Some(interval) = update.get("interval_minutes").and_then(Value::as_u64) {
            let clamped = interval.clamp(30, 10_080);
            if clamped != interval {
                notes.push(format!("自动更新间隔 {interval} 分钟已钳制为 {clamped}"));
                update.insert("interval_minutes".into(), json!(clamped));
            }
        }
    }
    // Cleanup policy normalization.
    if let Some(cleanup) = obj.get("cleanup").cloned() {
        if cleanup.is_object() {
            if let Ok(parsed) = serde_json::from_value::<CleanupPolicyData>(cleanup.clone()) {
                let normalized = parsed.normalized();
                if let Ok(normalized_value) = serde_json::to_value(&normalized) {
                    if normalized_value != cleanup {
                        notes.push("清理策略已按合法范围归一化".into());
                        obj.insert("cleanup".into(), normalized_value);
                    }
                }
            }
        }
    }
    // Auto backup policy normalization.
    if let Some(auto_backup) = obj.get("auto_backup").cloned() {
        if auto_backup.is_object() {
            if let Ok(parsed) = serde_json::from_value::<AutoBackupData>(auto_backup.clone()) {
                let normalized = parsed.normalized();
                if let Ok(normalized_value) = serde_json::to_value(&normalized) {
                    if normalized_value != auto_backup {
                        notes.push("自动备份策略已按合法范围归一化".into());
                        obj.insert("auto_backup".into(), normalized_value);
                    }
                }
            }
        }
    }
    // WebSocket settings normalization.
    if let Some(websocket) = obj.get("websocket").cloned() {
        if websocket.is_object() {
            if let Ok(parsed) = serde_json::from_value::<WebSocketSettingsData>(websocket.clone()) {
                let normalized = parsed.normalized();
                if let Ok(normalized_value) = serde_json::to_value(&normalized) {
                    if normalized_value != websocket {
                        notes.push("WebSocket 设置已规范化（Ping 间隔 / 消息上限 / 保存列表）".into());
                        obj.insert("websocket".into(), normalized_value);
                    }
                }
            }
        }
    }
    // Network string trimming.
    if let Some(network) = obj.get_mut("network").and_then(Value::as_object_mut) {
        for key in [
            "proxy_host",
            "proxy_port",
            "proxy_username",
            "proxy_bypass",
            "pac_url",
            "ca_cert_path",
            "client_cert_path",
        ] {
            if let Some(Value::String(text)) = network.get_mut(key) {
                let trimmed = text.trim().to_string();
                if &trimmed != text {
                    *text = trimmed;
                }
            }
        }
    }
    // Normalize legacy empty `body_mode` on collections too (kept empty =
    // auto-detect, so no transform needed) and ensure schema JSON stays valid.
    stable_pretty_json(value).map_err(|err| format!("迁移后的状态无法序列化：{err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load_state, save_state, state_path, AppStateData};
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-migrate-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn v1_state_is_backed_up_migrated_to_v2_and_notice_is_one_shot() {
        let dir = temp_dir("v1");
        let legacy = json!({
            "schema_version": 1,
            "theme": "light",
            "update_channel": "weird",
            "update": { "interval_minutes": 1 },
            "cleanup": { "history_max": 9999 },
            "auto_backup": { "interval_minutes": 0, "max_files": 999 },
            "websocket": { "ping_interval_ms": 9999999, "max_message_bytes": 1 },
            "network": { "pac_url": "  http://127.0.0.1/p.pac  " },
            "onboarding_completed": true
        });
        let raw = format!("{}\n", serde_json::to_string_pretty(&legacy).unwrap());
        fs::write(state_path(&dir), &raw).unwrap();

        let loaded = load_state(&dir).expect("v1 state should migrate and load");
        assert_eq!(loaded.schema_version, STATE_SCHEMA_VERSION);
        assert_eq!(loaded.schema_version, 2);
        assert_eq!(loaded.theme, "daylight");
        assert_eq!(loaded.update_channel, "stable");
        assert_eq!(loaded.update.interval_minutes, 30);
        assert_eq!(loaded.cleanup.history_max, 500);
        assert_eq!(loaded.auto_backup.interval_minutes, 1);
        assert_eq!(loaded.auto_backup.max_files, 100);
        assert_eq!(loaded.websocket.ping_interval_ms, 600_000);
        assert_eq!(loaded.websocket.max_message_bytes, 1024);
        assert_eq!(loaded.network.pac_url, "http://127.0.0.1/p.pac");
        assert!(loaded.onboarding_completed);

        let migrated_text = fs::read_to_string(state_path(&dir)).unwrap();
        let migrated_value: Value = serde_json::from_str(&migrated_text).unwrap();
        assert_eq!(migrated_value["schema_version"], 2);
        assert_eq!(migrated_value["theme"], "daylight");
        assert!(migrated_text.ends_with('\n'));

        let backup_dir = dir.join(MIGRATION_BACKUP_DIR);
        let backups: Vec<_> = fs::read_dir(&backup_dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(backups.len(), 1);
        let backup_name = backups[0].file_name().unwrap().to_string_lossy().to_string();
        assert!(backup_name.starts_with("state-pre-migration-v1-to-v2-"));
        assert!(backup_name.ends_with(".json"));
        assert_eq!(fs::read_to_string(&backups[0]).unwrap(), raw);

        let notice = take_migration_notice(&dir).expect("migration notice");
        assert!(notice.is_migrated());
        assert_eq!(notice.from_version, 1);
        assert_eq!(notice.to_version, 2);
        assert_eq!(notice.backup_file_name().as_deref(), Some(backup_name.as_str()));
        assert!(notice.notes.iter().any(|n| n.contains("清理策略")));
        assert!(notice.notes.iter().any(|n| n.contains("WebSocket")));
        assert!(take_migration_notice(&dir).is_none());
        assert!(!migration_notice_path(&dir).exists());
        let log = fs::read_to_string(dir.join(MIGRATION_LOG_FILE)).unwrap();
        assert!(log.contains("v1 -> v2 migrated"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_schema_is_treated_as_v1_and_system_theme_becomes_explicit() {
        let dir = temp_dir("noschema");
        fs::write(
            state_path(&dir),
            r#"{"theme":"system","update_channel":"nightly","collections":[]}"#,
        )
        .unwrap();
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.theme, "midnight");
        assert!(loaded.follow_system_theme);
        assert_eq!(loaded.update_channel, "nightly");
        let notice = take_migration_notice(&dir).unwrap();
        assert_eq!(notice.from_version, 1);
        assert!(notice.notes.iter().any(|n| n.contains("跟随系统")));
        assert_eq!(notice.backup_file_name().is_some(), true);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn future_schema_is_rejected_without_touching_data() {
        let dir = temp_dir("future");
        let raw = r#"{"schema_version":99,"theme":"midnight"}"#;
        fs::write(state_path(&dir), raw).unwrap();
        assert!(load_state(&dir).is_none());
        assert_eq!(fs::read_to_string(state_path(&dir)).unwrap(), raw);
        let notice = take_migration_notice(&dir).unwrap();
        assert!(notice.is_future());
        assert_eq!(notice.from_version, 99);
        assert_eq!(notice.to_version, 2);
        assert!(notice.error.as_deref().unwrap_or("").contains("99"));
        assert!(take_migration_notice(&dir).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_failure_aborts_migration_and_rolls_back_to_old_state() {
        let dir = temp_dir("rollback");
        let legacy = r#"{"schema_version":1,"theme":"light","onboarding_completed":true}"#;
        fs::write(state_path(&dir), legacy).unwrap();
        // Block backups/ by creating a regular file with that name.
        fs::write(dir.join(MIGRATION_BACKUP_DIR), b"not a directory").unwrap();
        let loaded = load_state(&dir).expect("old state should still load");
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.onboarding_completed, true);
        assert_eq!(fs::read_to_string(state_path(&dir)).unwrap(), legacy);
        let notice = take_migration_notice(&dir).unwrap();
        assert!(notice.is_failed());
        assert!(notice.error.as_deref().unwrap_or("").contains("迁移前备份失败"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v2_state_loads_without_migration_or_notice() {
        let dir = temp_dir("current");
        let mut state = AppStateData::default();
        state.theme = "warm".into();
        state.onboarding_completed = true;
        save_state(&dir, &state).unwrap();
        assert!(!dir.join(MIGRATION_BACKUP_DIR).exists());
        let loaded = load_state(&dir).unwrap();
        assert_eq!(loaded.theme, "warm");
        assert!(loaded.onboarding_completed);
        assert!(take_migration_notice(&dir).is_none());
        assert!(!dir.join(MIGRATION_LOG_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migration_chain_rejects_non_object_state() {
        let mut value = json!([]);
        assert!(migrate_state_value(&mut value, 1).is_err());
        let mut legacy = json!({"theme":"light"});
        let (to, notes) = migrate_state_value(&mut legacy, 0).unwrap();
        assert_eq!(to, STATE_SCHEMA_VERSION);
        assert!(notes.iter().any(|n| n.contains("无版本号")));
    }
}
