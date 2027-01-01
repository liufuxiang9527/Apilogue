//! UPD-13 update backup / rollback support.
//!
//! Before launching an update installer the app copies the running executable
//! into `<data_dir>/updates/backups/<from-version>-<timestamp>/`, records the
//! pending update and writes a small rollback helper script. A detached watchdog
//! restores the backup when the new version does not confirm startup (the
//! pending marker is cleared by the new version), and the same script can be
//! launched manually from the About page after the app exits.

use crate::UpdateError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::process::Stdio;

pub const PENDING_UPDATE_FILE: &str = "pending-install.json";
pub const LAST_BACKUP_FILE: &str = "last-backup.json";
pub const ROLLBACK_LOG_FILE: &str = "rollback.log";
pub const UPDATE_WATCHDOG_TIMEOUT_SECONDS: u32 = 120;

/// UPD-13: metadata for one executable backup created before an update.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateBackupRecord {
    pub schema_version: u32,
    pub from_version: String,
    pub to_version: String,
    pub created_at_ms: u64,
    pub target_path: String,
    pub backup_path: String,
    pub installer_path: String,
    pub backup_sha256: String,
    pub target_sha256: String,
    pub rollback_script_path: String,
}

/// Outcome of reconciling a pending update marker on startup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateRecovery {
    /// The new version is running (pending marker cleared, backup retained).
    Updated(UpdateBackupRecord),
    /// The installer did not replace the old version; old version still runs.
    KeptPrevious(UpdateBackupRecord),
    /// Current version is neither the recorded old nor new version.
    UnknownVersion {
        record: UpdateBackupRecord,
        current_version: String,
    },
}

pub fn update_root(data_dir: &Path) -> PathBuf {
    data_dir.join("updates")
}

pub fn pending_update_path(data_dir: &Path) -> PathBuf {
    update_root(data_dir).join(PENDING_UPDATE_FILE)
}

pub fn last_backup_path(data_dir: &Path) -> PathBuf {
    update_root(data_dir).join(LAST_BACKUP_FILE)
}

pub fn rollback_log_path(data_dir: &Path) -> PathBuf {
    update_root(data_dir).join(ROLLBACK_LOG_FILE)
}

pub fn rollback_script_path(data_dir: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        update_root(data_dir).join("rollback-last-update.ps1")
    }
    #[cfg(not(windows))]
    {
        update_root(data_dir).join("rollback-last-update.sh")
    }
}

fn io_error(context: &str, err: std::io::Error) -> UpdateError {
    UpdateError::Io(format!("{context}：{err}"))
}

fn sha256_file(path: &Path) -> Result<String, UpdateError> {
    let mut file =
        File::open(path).map_err(|err| io_error(&format!("无法读取 {}", path.display()), err))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buf)
            .map_err(|err| io_error(&format!("读取 {} 失败", path.display()), err))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn sanitize_component(value: &str) -> String {
    let mut out: String = value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        out.push_str("unknown");
    }
    out.chars().take(80).collect()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), UpdateError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| io_error(&format!("无法创建目录 {}", parent.display()), err))?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|err| UpdateError::Io(format!("序列化更新备份记录失败：{err}")))?;
    fs::write(path, format!("{text}\n"))
        .map_err(|err| io_error(&format!("写入 {} 失败", path.display()), err))
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, UpdateError> {
    let text = fs::read_to_string(path)
        .map_err(|err| io_error(&format!("读取 {} 失败", path.display()), err))?;
    serde_json::from_str(&text)
        .map_err(|err| UpdateError::Io(format!("解析更新备份记录失败：{err}")))
}

/// UPD-13: back up the current executable before launching an installer and
/// write the pending marker + rollback helper script.
pub fn prepare_update_backup(
    data_dir: &Path,
    current_exe: &Path,
    from_version: &str,
    to_version: &str,
    installer_path: &Path,
    now_ms: u64,
) -> Result<UpdateBackupRecord, UpdateError> {
    if !current_exe.is_file() {
        return Err(UpdateError::Io(format!(
            "当前可执行文件不存在，无法备份：{}",
            current_exe.display()
        )));
    }
    let target_sha256 = sha256_file(current_exe)?;
    let file_name = current_exe
        .file_name()
        .and_then(|name| name.to_str())
        .map(sanitize_component)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "apilogue-app.exe".to_string());
    let backup_dir = update_root(data_dir)
        .join("backups")
        .join(format!("{}-{now_ms}", sanitize_component(from_version)));
    fs::create_dir_all(&backup_dir)
        .map_err(|err| io_error(&format!("无法创建备份目录 {}", backup_dir.display()), err))?;
    let backup_path = backup_dir.join(file_name);
    fs::copy(current_exe, &backup_path)
        .map_err(|err| io_error("备份当前版本可执行文件失败", err))?;
    let backup_sha256 = sha256_file(&backup_path)?;
    if backup_sha256 != target_sha256 {
        let _ = fs::remove_file(&backup_path);
        return Err(UpdateError::Io(
            "备份校验失败：备份文件 SHA-256 与当前可执行文件不一致".into(),
        ));
    }
    let script_path = rollback_script_path(data_dir);
    let mut record = UpdateBackupRecord {
        schema_version: 1,
        from_version: from_version.to_string(),
        to_version: to_version.to_string(),
        created_at_ms: now_ms,
        target_path: current_exe.to_string_lossy().to_string(),
        backup_path: backup_path.to_string_lossy().to_string(),
        installer_path: installer_path.to_string_lossy().to_string(),
        backup_sha256,
        target_sha256,
        rollback_script_path: script_path.to_string_lossy().to_string(),
    };
    write_rollback_script(data_dir, &record)?;
    write_json(&pending_update_path(data_dir), &record)?;
    write_json(&last_backup_path(data_dir), &record)?;
    Ok(record)
}

/// UPD-13: latest available backup record (pending first, then last backup).
pub fn latest_update_backup(data_dir: &Path) -> Option<UpdateBackupRecord> {
    for path in [pending_update_path(data_dir), last_backup_path(data_dir)] {
        if let Ok(record) = read_json::<UpdateBackupRecord>(&path) {
            if !record.backup_path.is_empty() {
                return Some(record);
            }
        }
    }
    None
}

pub fn clear_pending_update(data_dir: &Path) {
    let _ = fs::remove_file(pending_update_path(data_dir));
}

/// UPD-13: read and clear the pending update marker after startup.
pub fn reconcile_pending_update(
    data_dir: &Path,
    current_version: &str,
) -> Result<Option<UpdateRecovery>, UpdateError> {
    let path = pending_update_path(data_dir);
    if !path.is_file() {
        return Ok(None);
    }
    let record: UpdateBackupRecord = read_json(&path)?;
    clear_pending_update(data_dir);
    if current_version == record.to_version {
        Ok(Some(UpdateRecovery::Updated(record)))
    } else if current_version == record.from_version {
        Ok(Some(UpdateRecovery::KeptPrevious(record)))
    } else {
        Ok(Some(UpdateRecovery::UnknownVersion {
            record,
            current_version: current_version.to_string(),
        }))
    }
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn sh_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn write_rollback_script(data_dir: &Path, record: &UpdateBackupRecord) -> Result<(), UpdateError> {
    let script_path = rollback_script_path(data_dir);
    if let Some(parent) = script_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| io_error(&format!("无法创建目录 {}", parent.display()), err))?;
    }
    let pending = pending_update_path(data_dir);
    let log = rollback_log_path(data_dir);
    let content = build_rollback_script(
        Path::new(&record.target_path),
        Path::new(&record.backup_path),
        &pending,
        &log,
        &record.from_version,
    );
    let mut file = File::create(&script_path)
        .map_err(|err| io_error(&format!("无法写入回滚脚本 {}", script_path.display()), err))?;
    file.write_all(content.as_bytes())
        .map_err(|err| io_error("写入回滚脚本失败", err))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

fn build_rollback_script(
    target: &Path,
    backup: &Path,
    pending: &Path,
    log: &Path,
    from_version: &str,
) -> String {
    let target = target.to_string_lossy();
    let backup = backup.to_string_lossy();
    let pending = pending.to_string_lossy();
    let log = log.to_string_lossy();
    #[cfg(windows)]
    {
        format!(
            r#"param(
    [string]$Mode = "manual",
    [int]$WaitPid = 0,
    [int]$TimeoutSeconds = 120,
    [string]$Restart = "yes"
)
$ErrorActionPreference = "Continue"
$target = {target}
$backup = {backup}
$pending = {pending}
$log = {log}
function Write-Log([string]$message) {{
    try {{
        Add-Content -LiteralPath $log -Value ("{{0}} {{1}}" -f (Get-Date).ToUniversalTime().ToString("o"), $message) -Encoding UTF8
    }} catch {{}}
}}
if ($WaitPid -gt 0) {{
    try {{
        $proc = Get-Process -Id $WaitPid -ErrorAction SilentlyContinue
        if ($proc) {{ $proc.WaitForExit() }}
    }} catch {{}}
}}
if ($Mode -eq "watch") {{
    $deadline = (Get-Date).AddSeconds([Math]::Max(1, $TimeoutSeconds))
    while ((Get-Date) -lt $deadline) {{
        if (-not (Test-Path -LiteralPath $pending)) {{
            Write-Log "watch: new version confirmed, no rollback needed"
            exit 0
        }}
        Start-Sleep -Milliseconds 500
    }}
    Write-Log "watch: timeout, restoring previous version"
}}
$restored = $false
for ($i = 0; $i -lt 20; $i++) {{
    if (Test-Path -LiteralPath $backup) {{
        try {{
            $dir = Split-Path -Parent $target
            if ($dir -and -not (Test-Path -LiteralPath $dir)) {{
                New-Item -ItemType Directory -Force -Path $dir | Out-Null
            }}
            Copy-Item -LiteralPath $backup -Destination $target -Force -ErrorAction Stop
            $restored = $true
            break
        }} catch {{
            Start-Sleep -Milliseconds 500
        }}
    }} else {{
        break
    }}
}}
if ($restored) {{
    if (Test-Path -LiteralPath $pending) {{
        try {{ Remove-Item -LiteralPath $pending -Force -ErrorAction SilentlyContinue }} catch {{}}
    }}
    Write-Log "restored previous version {from_version} from backup"
    if ($Restart -ne "no") {{
        try {{ Start-Process -FilePath $target -ErrorAction SilentlyContinue | Out-Null }} catch {{}}
    }}
    exit 0
}}
Write-Log "restore failed: backup missing or target locked"
exit 1
"#,
            target = ps_quote(&target),
            backup = ps_quote(&backup),
            pending = ps_quote(&pending),
            log = ps_quote(&log),
            from_version = from_version.replace('"', ""),
        )
    }
    #[cfg(not(windows))]
    {
        format!(
            r#"#!/bin/sh
MODE="${{1:-manual}}"
WAIT_PID="${{2:-0}}"
TIMEOUT="${{3:-120}}"
RESTART="${{4:-yes}}"
TARGET={target}
BACKUP={backup}
PENDING={pending}
LOG={log}
log() {{ printf '%s %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ 2>/dev/null || echo now)" "$1" >> "$LOG" 2>/dev/null || true; }}
if [ "$WAIT_PID" -gt 0 ] 2>/dev/null; then
  while kill -0 "$WAIT_PID" 2>/dev/null; do sleep 0.5; done
fi
if [ "$MODE" = "watch" ]; then
  i=0
  limit=$((TIMEOUT * 2))
  while [ "$i" -lt "$limit" ]; do
    if [ ! -f "$PENDING" ]; then log "watch: new version confirmed, no rollback needed"; exit 0; fi
    sleep 0.5
    i=$((i + 1))
  done
  log "watch: timeout, restoring previous version"
fi
for i in 1 2 3 4 5 6 7 8 9 10; do
  if [ -f "$BACKUP" ]; then
    if cp "$BACKUP" "$TARGET" 2>/dev/null; then
      chmod +x "$TARGET" 2>/dev/null || true
      rm -f "$PENDING" 2>/dev/null || true
      log "restored previous version {from_version} from backup"
      if [ "$RESTART" != "no" ]; then ("$TARGET" >/dev/null 2>&1 &); fi
      exit 0
    fi
  fi
  sleep 0.5
done
log "restore failed: backup missing or target locked"
exit 1
"#,
            target = sh_quote(&target),
            backup = sh_quote(&backup),
            pending = sh_quote(&pending),
            log = sh_quote(&log),
            from_version = from_version.replace('\'', ""),
        )
    }
}

fn spawn_rollback_script(
    data_dir: &Path,
    record: &UpdateBackupRecord,
    mode: &str,
    wait_pid: u32,
    timeout_seconds: u32,
    restart_target: bool,
) -> Result<(), UpdateError> {
    let script = if record.rollback_script_path.is_empty() {
        rollback_script_path(data_dir)
    } else {
        PathBuf::from(&record.rollback_script_path)
    };
    if !script.is_file() {
        return Err(UpdateError::Io(format!(
            "回滚脚本不存在：{}",
            script.display()
        )));
    }
    let restart = if restart_target { "yes" } else { "no" };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(&script)
            .args([
                mode,
                &wait_pid.to_string(),
                &timeout_seconds.to_string(),
                restart,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|err| io_error("启动回滚脚本失败", err))
    }
    #[cfg(not(windows))]
    {
        Command::new("/bin/sh")
            .arg(&script)
            .args([
                mode,
                &wait_pid.to_string(),
                &timeout_seconds.to_string(),
                restart,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|err| io_error("启动回滚脚本失败", err))
    }
}

/// UPD-13: launch the detached watchdog that restores the backup if the new
/// version does not clear the pending marker within the grace period.
pub fn spawn_update_watchdog(
    data_dir: &Path,
    record: &UpdateBackupRecord,
    wait_pid: u32,
) -> Result<(), UpdateError> {
    spawn_rollback_script(
        data_dir,
        record,
        "watch",
        wait_pid,
        UPDATE_WATCHDOG_TIMEOUT_SECONDS,
        true,
    )
}

/// UPD-13: launch the rollback helper manually (wait for current app exit,
/// restore backup and restart the previous version).
pub fn spawn_manual_rollback(
    data_dir: &Path,
    record: &UpdateBackupRecord,
    wait_pid: u32,
) -> Result<(), UpdateError> {
    spawn_rollback_script(data_dir, record, "manual", wait_pid, 0, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256_hex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    fn temp_root(name: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "apilogue-update-rollback-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn update_backup_reconcile_and_script_generation() {
        let root = temp_root("reconcile");
        let data_dir = root.join("data");
        let target = root.join("apilogue-app.exe");
        let installer = root.join("installer.exe");
        fs::write(&target, b"old-binary-v1").unwrap();
        fs::write(&installer, b"installer").unwrap();
        let record =
            prepare_update_backup(&data_dir, &target, "0.6.2", "0.7.0", &installer, 1000).unwrap();
        assert_eq!(record.backup_sha256, sha256_hex(b"old-binary-v1"));
        assert_eq!(
            fs::read(Path::new(&record.backup_path)).unwrap(),
            b"old-binary-v1"
        );
        assert!(pending_update_path(&data_dir).is_file());
        assert!(last_backup_path(&data_dir).is_file());
        let script = fs::read_to_string(rollback_script_path(&data_dir)).unwrap();
        assert!(script.contains("0.6.2"));
        assert!(script.contains("Copy-Item") || script.contains("cp "));
        assert_eq!(
            latest_update_backup(&data_dir).unwrap().backup_path,
            record.backup_path
        );

        // Still on the old version => update did not install; marker cleared,
        // backup retained for manual rollback.
        let outcome = reconcile_pending_update(&data_dir, "0.6.2")
            .unwrap()
            .unwrap();
        assert!(matches!(outcome, UpdateRecovery::KeptPrevious(_)));
        assert!(!pending_update_path(&data_dir).is_file());
        assert!(Path::new(&record.backup_path).is_file());

        // New version starts => pending cleared and reported as updated.
        let _ =
            prepare_update_backup(&data_dir, &target, "0.6.2", "0.7.0", &installer, 2000).unwrap();
        let outcome = reconcile_pending_update(&data_dir, "0.7.0")
            .unwrap()
            .unwrap();
        assert!(matches!(outcome, UpdateRecovery::Updated(_)));
        assert!(!pending_update_path(&data_dir).is_file());

        // Unexpected version is reported without deleting the backup.
        let _ =
            prepare_update_backup(&data_dir, &target, "0.6.2", "0.7.0", &installer, 3000).unwrap();
        let outcome = reconcile_pending_update(&data_dir, "0.8.0")
            .unwrap()
            .unwrap();
        assert!(matches!(
            outcome,
            UpdateRecovery::UnknownVersion {
                current_version,
                ..
            } if current_version == "0.8.0"
        ));
        assert!(prepare_update_backup(
            &data_dir,
            &root.join("missing.exe"),
            "0.6.2",
            "0.7.0",
            &installer,
            4000
        )
        .is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rollback_script_restores_backup_and_clears_pending() {
        let root = temp_root("script");
        let data_dir = root.join("data");
        let target = root.join("fake-apilogue.exe");
        let installer = root.join("installer.exe");
        fs::write(&target, b"old-good-version").unwrap();
        fs::write(&installer, b"installer").unwrap();
        let record =
            prepare_update_backup(&data_dir, &target, "0.6.2", "0.7.0", &installer, 1000).unwrap();
        // Simulate a failed / broken new version overwriting the executable.
        fs::write(&target, b"new-broken-version").unwrap();
        spawn_rollback_script(&data_dir, &record, "manual", 0, 0, false).unwrap();
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut restored = false;
        let mut log = String::new();
        while Instant::now() < deadline {
            let bytes_ok = fs::read(&target)
                .map(|bytes| bytes == b"old-good-version")
                .unwrap_or(false);
            log = fs::read_to_string(rollback_log_path(&data_dir)).unwrap_or_default();
            if bytes_ok && log.contains("restored previous version 0.6.2") {
                restored = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        assert!(restored, "rollback script did not restore backup in time");
        assert!(!pending_update_path(&data_dir).is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
