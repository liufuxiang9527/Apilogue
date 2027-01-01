//! Online update core (M16): manifest parsing, SemVer comparison, SHA-256
//! checksum and Ed25519 signature verification, plus streaming download.
//!
//! The module is UI-free and network-only through `reqwest::blocking`, so it
//! can be unit tested with an in-process loopback server. Update requests honor
//! the application's global proxy / direct / TLS settings supplied through
//! [`UpdateNetConfig`].

use base64::Engine as _;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use url::Url;

pub mod delta;
pub mod rollback;
pub use delta::*;
pub use rollback::*;

/// Manifest schema version supported by this build.
pub const MANIFEST_SCHEMA: u32 = 1;

/// Embedded Ed25519 public key (base64, 32 bytes) used to verify update
/// packages. Release signing keeps the private key offline.
pub const EMBEDDED_PUBLIC_KEY_B64: &str = "xitDjs/xz2ZTuQ4mBMpE4FgBjUYHH4C+5NYgz2N11Tg=";

/// Environment override for development / local verification (`base64` 32-byte
/// Ed25519 public key). Real releases must rely on the embedded key.
pub const PUBLIC_KEY_ENV: &str = "APILOGUE_UPDATE_PUBLIC_KEY";

/// Default GitHub Releases manifest URL for a channel (UPD-01 / UPD-12).
pub fn default_manifest_url(channel: &str) -> String {
    match channel {
        "beta" => "https://github.com/await-ll/Apilogue/releases/download/beta/latest.json".into(),
        "nightly" => {
            "https://github.com/await-ll/Apilogue/releases/download/nightly/latest.json".into()
        }
        _ => "https://github.com/await-ll/Apilogue/releases/latest/download/latest.json".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    InvalidManifest(String),
    InvalidUrl(String),
    InsecureUrl(String),
    Network(String),
    HttpStatus(u16, String),
    Io(String),
    Downgrade { current: String, latest: String },
    ChecksumMismatch { expected: String, actual: String },
    SignatureInvalid(String),
    DeltaInvalid(String),
    Cancelled,
    Config(String),
}

impl UpdateError {
    /// Short stable code used by tests / diagnostics (I18N-12 friendly).
    pub fn code(&self) -> &'static str {
        match self {
            UpdateError::InvalidManifest(_) => "invalid_manifest",
            UpdateError::InvalidUrl(_) => "invalid_url",
            UpdateError::InsecureUrl(_) => "insecure_url",
            UpdateError::Network(_) => "network",
            UpdateError::HttpStatus(_, _) => "http_status",
            UpdateError::Io(_) => "io",
            UpdateError::Downgrade { .. } => "downgrade",
            UpdateError::ChecksumMismatch { .. } => "checksum_mismatch",
            UpdateError::SignatureInvalid(_) => "signature_invalid",
            UpdateError::DeltaInvalid(_) => "delta_invalid",
            UpdateError::Cancelled => "cancelled",
            UpdateError::Config(_) => "config",
        }
    }
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpdateError::InvalidManifest(msg) => write!(f, "更新清单无效：{msg}"),
            UpdateError::InvalidUrl(msg) => write!(f, "更新地址无效：{msg}"),
            UpdateError::InsecureUrl(url) => {
                write!(f, "更新地址必须使用 HTTPS（仅允许本机回环地址用于测试）：{url}")
            }
            UpdateError::Network(msg) => write!(f, "网络错误：{msg}"),
            UpdateError::HttpStatus(code, detail) => {
                if detail.is_empty() {
                    write!(f, "更新服务器返回 HTTP {code}")
                } else {
                    write!(f, "更新服务器返回 HTTP {code}：{detail}")
                }
            }
            UpdateError::Io(msg) => write!(f, "文件读写失败：{msg}"),
            UpdateError::Downgrade { current, latest } => write!(
                f,
                "更新清单版本 v{latest} 低于当前版本 v{current}，已拒绝降级"
            ),
            UpdateError::ChecksumMismatch { expected, actual } => write!(
                f,
                "更新包 SHA-256 校验失败（期望 {}…，实际 {}…），已删除下载文件",
                short_hex(expected),
                short_hex(actual)
            ),
            UpdateError::SignatureInvalid(msg) => {
                write!(f, "更新包 Ed25519 签名校验失败：{msg}，已删除下载文件")
            }
            UpdateError::DeltaInvalid(msg) => write!(f, "差量更新包无效：{msg}"),
            UpdateError::Cancelled => write!(f, "已取消下载，临时文件已清理"),
            UpdateError::Config(msg) => write!(f, "更新网络配置错误：{msg}"),
        }
    }
}

impl std::error::Error for UpdateError {}

fn short_hex(text: &str) -> &str {
    if text.len() > 8 { &text[..8] } else { text }
}

fn default_schema() -> u32 {
    1
}

fn default_rollout_percentage() -> u32 {
    100
}

/// UPD-17: staged rollout configuration in the update manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RolloutInfo {
    /// Eligible device percentage (`0–100`; 0 pauses the rollout, 100 = all).
    #[serde(default = "default_rollout_percentage")]
    pub percentage: u32,
    /// Optional salt to reshuffle device buckets between release waves.
    #[serde(default)]
    pub salt: String,
}

impl Default for RolloutInfo {
    fn default() -> Self {
        Self {
            percentage: 100,
            salt: String::new(),
        }
    }
}

/// UPD-16: optional delta update package descriptor in the manifest.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DeltaInfo {
    /// Installed version this delta can patch from.
    pub from_version: String,
    /// Download URL of the delta patch package.
    pub url: String,
    /// Delta package size in bytes (0 = unknown).
    pub size: u64,
    /// SHA-256 of the delta package file.
    pub sha256: String,
    /// Base64 Ed25519 signature over the delta package bytes.
    pub signature: String,
    /// Optional SHA-256 of the base executable used to create the patch.
    pub base_sha256: String,
}

/// `latest.json` manifest published with each release (UPD-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    #[serde(default = "default_schema")]
    pub schema: u32,
    /// Optional channel marker; when present it must match the requested one.
    #[serde(default)]
    pub channel: Option<String>,
    /// SemVer version string, e.g. `0.7.0` (leading `v` tolerated).
    pub version: String,
    #[serde(default)]
    pub release_date: String,
    /// UPD-04: security release badge.
    #[serde(default)]
    pub security: bool,
    /// Markdown release notes (zh-CN fallback / default).
    #[serde(default)]
    pub notes: String,
    /// I18N-14: optional English release notes selected when UI language is en-US.
    #[serde(default)]
    pub notes_en: String,
    /// Download URL (absolute, or relative to the manifest URL).
    pub url: String,
    /// Installer size in bytes (0 = unknown).
    #[serde(default)]
    pub size: u64,
    /// Lowercase or uppercase hex SHA-256 of the installer.
    #[serde(default)]
    pub sha256: String,
    /// Base64 Ed25519 signature over the installer bytes.
    #[serde(default)]
    pub signature: String,
    /// UPD-17: optional staged rollout filter (absent = 100%).
    #[serde(default)]
    pub rollout: Option<RolloutInfo>,
    /// UPD-16: optional delta package from the previous installed version.
    #[serde(default)]
    pub delta: Option<DeltaInfo>,
}

/// Parse and validate a `latest.json` manifest. Validation checks schema,
/// SemVer, download URL syntax and SHA-256 shape (signature is required at
/// install/download time so a manifest can still describe its channel).
pub fn parse_manifest(text: &str) -> Result<ReleaseManifest, UpdateError> {
    let mut manifest: ReleaseManifest = serde_json::from_str(text)
        .map_err(|e| UpdateError::InvalidManifest(format!("JSON 解析失败：{e}")))?;
    if manifest.schema == 0 || manifest.schema > MANIFEST_SCHEMA {
        return Err(UpdateError::InvalidManifest(format!(
            "不支持的清单 schema 版本 {}（当前支持 1）",
            manifest.schema
        )));
    }
    let version = normalized_version(&manifest.version)?;
    if version.is_empty() {
        return Err(UpdateError::InvalidManifest("缺少 version".into()));
    }
    let url = manifest.url.trim();
    if url.is_empty() {
        return Err(UpdateError::InvalidManifest("缺少安装包下载地址 url".into()));
    }
    if Url::parse(url).is_err() {
        // Relative URLs are resolved against the manifest URL later.
        if url.starts_with('/') || url.contains("://") {
            return Err(UpdateError::InvalidManifest(format!(
                "下载地址 `{url}` 不是有效 URL"
            )));
        }
    }
    let sha = manifest.sha256.trim();
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UpdateError::InvalidManifest(
            "sha256 必须为 64 位十六进制字符串".into(),
        ));
    }
    if let Some(rollout) = &manifest.rollout {
        if rollout.percentage > 100 {
            return Err(UpdateError::InvalidManifest(
                "rollout.percentage 必须为 0–100".into(),
            ));
        }
    }
    if let Some(delta) = &mut manifest.delta {
        let from_version = normalized_version(&delta.from_version)?;
        if from_version.is_empty() {
            return Err(UpdateError::InvalidManifest(
                "delta.from_version 不能为空".into(),
            ));
        }
        delta.from_version = from_version;
        let delta_url = delta.url.trim();
        if delta_url.is_empty() {
            return Err(UpdateError::InvalidManifest(
                "delta.url 不能为空".into(),
            ));
        }
        if Url::parse(delta_url).is_err() && !delta_url.starts_with('/') && !delta_url.contains("://") {
            // Relative URLs are resolved against the manifest URL later.
        } else if Url::parse(delta_url).is_err() {
            return Err(UpdateError::InvalidManifest(format!(
                "delta.url `{delta_url}` 不是有效 URL"
            )));
        }
        let delta_sha = delta.sha256.trim();
        if delta_sha.len() != 64 || !delta_sha.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(UpdateError::InvalidManifest(
                "delta.sha256 必须为 64 位十六进制字符串".into(),
            ));
        }
        let base_sha = delta.base_sha256.trim();
        if !base_sha.is_empty()
            && (base_sha.len() != 64 || !base_sha.chars().all(|c| c.is_ascii_hexdigit()))
        {
            return Err(UpdateError::InvalidManifest(
                "delta.base_sha256 必须为 64 位十六进制字符串".into(),
            ));
        }
        delta.url = delta_url.to_string();
        delta.sha256 = delta_sha.to_ascii_lowercase();
        delta.base_sha256 = base_sha.to_ascii_lowercase();
    }
    Ok(ReleaseManifest {
        version: version.to_string(),
        url: url.to_string(),
        sha256: sha.to_ascii_lowercase(),
        ..manifest
    })
}

fn normalized_version(raw: &str) -> Result<String, UpdateError> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    semver::Version::parse(trimmed)
        .map(|v| v.to_string())
        .map_err(|e| UpdateError::InvalidManifest(format!("版本号 `{raw}` 不是有效 SemVer：{e}")))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionRelation {
    Newer,
    Same,
    Older,
}

/// SemVer comparison between the running version and the manifest version.
pub fn compare_versions(current: &str, candidate: &str) -> Result<VersionRelation, UpdateError> {
    let cur = semver::Version::parse(current.trim().trim_start_matches(['v', 'V']))
        .map_err(|e| UpdateError::InvalidManifest(format!("当前版本 `{current}` 无效：{e}")))?;
    let cand = semver::Version::parse(candidate.trim().trim_start_matches(['v', 'V']))
        .map_err(|e| UpdateError::InvalidManifest(format!("候选版本 `{candidate}` 无效：{e}")))?;
    Ok(match cand.cmp(&cur) {
        std::cmp::Ordering::Greater => VersionRelation::Newer,
        std::cmp::Ordering::Equal => VersionRelation::Same,
        std::cmp::Ordering::Less => VersionRelation::Older,
    })
}

/// Outcome of evaluating a manifest against the current version and the
/// skipped version (UPD-02 / UPD-03 / UPD-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckResult {
    UpToDate {
        current: String,
        latest: String,
    },
    Available {
        manifest: ReleaseManifest,
    },
    Skipped {
        manifest: ReleaseManifest,
    },
    /// UPD-17: newer release exists but the current device is outside the
    /// staged rollout percentage.
    Withheld {
        manifest: ReleaseManifest,
        percentage: u32,
        bucket: u32,
    },
}

/// UPD-17: deterministic device bucket (`0–99`) derived from install id,
/// target version and optional rollout salt.
pub fn rollout_bucket(device_id: &str, version: &str, salt: &str) -> u32 {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let key = format!("{}:{}:{}", device_id.trim(), version, salt.trim());
    let digest = Sha256::digest(key.as_bytes());
    let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    value % 100
}

/// UPD-17: whether a device is eligible for a staged rollout of `version`.
pub fn rollout_eligible(rollout: &RolloutInfo, device_id: &str, version: &str) -> bool {
    let percentage = rollout.percentage.min(100);
    if percentage >= 100 {
        return true;
    }
    if percentage == 0 {
        return false;
    }
    rollout_bucket(device_id, version, &rollout.salt) < percentage
}

/// UPD-17: evaluate the manifest with staged-rollout filtering for `device_id`.
/// Skipped versions still return `Skipped`; offline package import uses
/// [`evaluate_manifest`] directly and intentionally bypasses rollout filtering.
pub fn evaluate_manifest_for_device(
    manifest: ReleaseManifest,
    current_version: &str,
    channel: &str,
    skipped_version: &str,
    device_id: &str,
) -> Result<CheckResult, UpdateError> {
    match evaluate_manifest(manifest, current_version, channel, skipped_version)? {
        CheckResult::Available { manifest } => {
            if let Some(rollout) = manifest.rollout.clone() {
                if rollout.percentage < 100
                    && !rollout_eligible(&rollout, device_id, &manifest.version)
                {
                    let bucket = rollout_bucket(device_id, &manifest.version, &rollout.salt);
                    return Ok(CheckResult::Withheld {
                        manifest,
                        percentage: rollout.percentage,
                        bucket,
                    });
                }
            }
            Ok(CheckResult::Available { manifest })
        }
        other => Ok(other),
    }
}

pub fn evaluate_manifest(
    manifest: ReleaseManifest,
    current_version: &str,
    channel: &str,
    skipped_version: &str,
) -> Result<CheckResult, UpdateError> {
    if let Some(marker) = manifest.channel.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if !marker.eq_ignore_ascii_case(channel) {
            return Err(UpdateError::InvalidManifest(format!(
                "清单通道 `{marker}` 与当前通道 `{channel}` 不一致"
            )));
        }
    }
    match compare_versions(current_version, &manifest.version)? {
        VersionRelation::Newer => {
            if manifest.version.trim() == skipped_version.trim().trim_start_matches(['v', 'V']) {
                Ok(CheckResult::Skipped { manifest })
            } else {
                Ok(CheckResult::Available { manifest })
            }
        }
        VersionRelation::Same => Ok(CheckResult::UpToDate {
            current: current_version.trim().trim_start_matches(['v', 'V']).to_string(),
            latest: manifest.version,
        }),
        VersionRelation::Older => Err(UpdateError::Downgrade {
            current: current_version.trim().trim_start_matches(['v', 'V']).to_string(),
            latest: manifest.version,
        }),
    }
}

/// Resolve the installer download URL against an optional mirror (UPD-01).
/// - A non-empty mirror replaces the origin and uses the manifest file name.
/// - Otherwise relative `url` values resolve against the manifest URL.
pub fn resolve_download_url(
    manifest_url: &str,
    manifest: &ReleaseManifest,
    mirror_url: &str,
) -> Result<String, UpdateError> {
    resolve_asset_url(manifest_url, &manifest.url, mirror_url)
}

fn resolve_asset_url(
    manifest_url: &str,
    raw: &str,
    mirror_url: &str,
) -> Result<String, UpdateError> {
    let raw = raw.trim();
    let parsed = Url::parse(raw);
    if parsed.is_ok() && mirror_url.trim().is_empty() {
        return Ok(raw.to_string());
    }
    let mirror = mirror_url.trim();
    if !mirror.is_empty() {
        let base = mirror.trim_end_matches('/');
        let file = if let Ok(u) = Url::parse(raw) {
            u.path_segments()
                .and_then(|mut segs| segs.next_back().map(str::to_string))
                .unwrap_or_else(|| "update.bin".to_string())
        } else {
            raw.rsplit('/').next().unwrap_or("update.bin").to_string()
        };
        let file = if file.is_empty() { "update.bin".to_string() } else { file };
        return Ok(format!("{base}/{file}"));
    }
    let base = Url::parse(manifest_url)
        .map_err(|e| UpdateError::InvalidUrl(format!("清单地址 `{manifest_url}`：{e}")))?;
    base.join(raw)
        .map(|u| u.to_string())
        .map_err(|e| UpdateError::InvalidUrl(format!("无法解析下载地址 `{raw}`：{e}")))
}

/// UPD-16: resolved package choice for the current device / version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePackageChoice {
    Full {
        url: String,
        size: u64,
    },
    Delta {
        from_version: String,
        url: String,
        size: u64,
    },
}

impl UpdatePackageChoice {
    pub fn url(&self) -> &str {
        match self {
            UpdatePackageChoice::Full { url, .. } | UpdatePackageChoice::Delta { url, .. } => url,
        }
    }

    pub fn size(&self) -> u64 {
        match self {
            UpdatePackageChoice::Full { size, .. } | UpdatePackageChoice::Delta { size, .. } => *size,
        }
    }

    pub fn is_delta(&self) -> bool {
        matches!(self, UpdatePackageChoice::Delta { .. })
    }
}

/// UPD-16: choose a delta package when it matches the running version / base
/// hash and is smaller than the full package; otherwise fall back to the full
/// package. `base_sha256` is the SHA-256 of the current executable (only
/// needed when the manifest delta declares `base_sha256`).
pub fn choose_update_package(
    manifest: &ReleaseManifest,
    current_version: &str,
    manifest_url: &str,
    mirror_url: &str,
    base_sha256: Option<&str>,
) -> Result<UpdatePackageChoice, UpdateError> {
    let full_url = resolve_download_url(manifest_url, manifest, mirror_url)?;
    let current = current_version.trim().trim_start_matches(['v', 'V']);
    if let Some(delta) = &manifest.delta {
        let from_matches = delta
            .from_version
            .trim()
            .trim_start_matches(['v', 'V'])
            == current;
        let size_smaller = delta.size == 0
            || manifest.size == 0
            || delta.size < manifest.size;
        let base_matches = if delta.base_sha256.trim().is_empty() {
            true
        } else {
            base_sha256
                .map(|sha| sha.trim().eq_ignore_ascii_case(delta.base_sha256.trim()))
                .unwrap_or(false)
        };
        if from_matches && size_smaller && base_matches {
            let delta_url = resolve_asset_url(manifest_url, &delta.url, mirror_url)?;
            return Ok(UpdatePackageChoice::Delta {
                from_version: delta.from_version.clone(),
                url: delta_url,
                size: delta.size,
            });
        }
    }
    Ok(UpdatePackageChoice::Full {
        url: full_url,
        size: manifest.size,
    })
}

/// UPD-16: filename used for a downloaded delta patch in `data/updates/`.
pub fn delta_file_name(from_version: &str, to_version: &str) -> String {
    let clean = |value: &str| -> String {
        let text: String = value
            .trim()
            .trim_start_matches(['v', 'V'])
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
            .collect();
        if text.is_empty() { "unknown".to_string() } else { text }
    };
    format!("delta-{}-to-{}.patch", clean(from_version), clean(to_version))
}

/// Network options derived from the global proxy / TLS settings (UPD-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateNetConfig {
    pub proxy: Option<String>,
    pub direct: bool,
    pub verify_tls: bool,
    pub ca_cert_path: Option<String>,
}

impl Default for UpdateNetConfig {
    fn default() -> Self {
        Self {
            proxy: None,
            direct: false,
            verify_tls: true,
            ca_cert_path: None,
        }
    }
}

fn is_loopback_host(host: Option<&str>) -> bool {
    matches!(
        host.map(str::trim).unwrap_or(""),
        "127.0.0.1" | "localhost" | "::1" | "[::1]"
    )
}

/// Validate that an update URL uses HTTPS (or loopback HTTP for local tests).
pub fn validate_update_url(raw: &str) -> Result<Url, UpdateError> {
    let url = Url::parse(raw.trim())
        .map_err(|e| UpdateError::InvalidUrl(format!("`{raw}`：{e}")))?;
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback_host(url.host_str()) => Ok(url),
        "http" => Err(UpdateError::InsecureUrl(url.to_string())),
        other => Err(UpdateError::InsecureUrl(format!("{}://{}", other, raw))),
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Load one or more PEM certificates (used as custom root CAs for HTTPS update
/// requests, SEC-04 integration).
pub fn load_ca_certificates(path: &str) -> Result<Vec<reqwest::Certificate>, UpdateError> {
    let text = fs::read_to_string(path)
        .map_err(|e| UpdateError::Config(format!("无法读取自定义 CA 证书 `{path}`：{e}")))?;
    let mut certs = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let after = &rest[start..];
        let Some(end_rel) = after.find("-----END CERTIFICATE-----") else {
            return Err(UpdateError::Config(format!(
                "自定义 CA 证书 `{path}` 含未闭合的 CERTIFICATE 块"
            )));
        };
        let end = end_rel + "-----END CERTIFICATE-----".len();
        let block = &after[..end];
        let cert = reqwest::Certificate::from_pem(block.as_bytes())
            .map_err(|e| UpdateError::Config(format!("自定义 CA 证书 `{path}` 解析失败：{e}")))?;
        certs.push(cert);
        rest = &after[end..];
    }
    if certs.is_empty() {
        return Err(UpdateError::Config(format!(
            "自定义 CA 证书 `{path}` 中未找到 CERTIFICATE 块"
        )));
    }
    Ok(certs)
}

fn build_client(
    net: &UpdateNetConfig,
    timeout: Duration,
) -> Result<reqwest::blocking::Client, UpdateError> {
    let mut builder = reqwest::blocking::Client::builder()
        .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::limited(5));
    if !net.verify_tls {
        builder = builder.danger_accept_invalid_certs(true);
    }
    if let Some(path) = non_empty(&net.ca_cert_path) {
        for cert in load_ca_certificates(path)? {
            builder = builder.add_root_certificate(cert);
        }
    }
    if net.direct {
        builder = builder.no_proxy();
    } else if let Some(proxy) = non_empty(&net.proxy) {
        let parsed = apilogue_http::reqwest_proxy_from_url(proxy)
            .map_err(|e| UpdateError::Config(format!("无效的更新代理 `{proxy}`：{e}")))?;
        builder = builder.no_proxy().proxy(parsed);
    }
    builder
        .build()
        .map_err(|e| UpdateError::Config(format!("无法初始化更新 HTTP 客户端：{e}")))
}

/// Fetch and parse a manifest (UPD-01 / UPD-02).
pub fn fetch_manifest(
    manifest_url: &str,
    net: &UpdateNetConfig,
) -> Result<ReleaseManifest, UpdateError> {
    validate_update_url(manifest_url)?;
    let client = build_client(net, Duration::from_secs(15))?;
    let resp = client
        .get(manifest_url)
        .send()
        .map_err(|e| UpdateError::Network(format!("请求 `{manifest_url}` 失败：{e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let detail = resp
            .text()
            .unwrap_or_default()
            .chars()
            .take(160)
            .collect::<String>();
        return Err(UpdateError::HttpStatus(status.as_u16(), detail));
    }
    let text = resp
        .text()
        .map_err(|e| UpdateError::Network(format!("读取清单响应失败：{e}")))?;
    parse_manifest(&text)
}

/// Resolve the embedded public key, honoring the development override env var.
pub fn effective_public_key() -> String {
    match std::env::var(PUBLIC_KEY_ENV) {
        Ok(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => EMBEDDED_PUBLIC_KEY_B64.to_string(),
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn verify_sha256_hex(bytes: &[u8], expected: &str) -> Result<String, UpdateError> {
    let actual = sha256_hex(bytes);
    let expected = expected.trim().to_ascii_lowercase();
    if actual != expected {
        return Err(UpdateError::ChecksumMismatch {
            expected,
            actual,
        });
    }
    Ok(actual)
}

/// Verify an Ed25519 signature (base64) over raw bytes with a base64 public key.
pub fn verify_ed25519(
    public_key_b64: &str,
    message: &[u8],
    signature_b64: &str,
) -> Result<(), UpdateError> {
    let key = base64::engine::general_purpose::STANDARD
        .decode(public_key_b64.trim())
        .map_err(|e| UpdateError::Config(format!("更新公钥不是有效 Base64：{e}")))?;
    if key.len() != 32 {
        return Err(UpdateError::Config(format!(
            "更新公钥长度应为 32 字节，实际为 {}",
            key.len()
        )));
    }
    let sig = base64::engine::general_purpose::STANDARD
        .decode(signature_b64.trim())
        .map_err(|e| UpdateError::SignatureInvalid(format!("签名字段不是有效 Base64：{e}")))?;
    if sig.len() != 64 {
        return Err(UpdateError::SignatureInvalid(format!(
            "签名长度应为 64 字节，实际为 {}",
            sig.len()
        )));
    }
    let verifier = UnparsedPublicKey::new(&ED25519, &key);
    verifier
        .verify(message, &sig)
        .map_err(|_| UpdateError::SignatureInvalid("公钥不匹配或安装包已被篡改".into()))
}

/// UPD-14: result of verifying an offline update package (manifest + installer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflinePackageCheck {
    pub manifest: ReleaseManifest,
    pub sha256: String,
}

/// UPD-14: verify a manually downloaded offline update package using the same
/// rules as online updates: manifest parsing, channel / downgrade checks,
/// size match, SHA-256 and Ed25519 signature validation.
pub fn verify_offline_update_package(
    manifest_text: &str,
    package_bytes: &[u8],
    current_version: &str,
    channel: &str,
    public_key_b64: &str,
) -> Result<OfflinePackageCheck, UpdateError> {
    let manifest = parse_manifest(manifest_text)?;
    let manifest = match evaluate_manifest(manifest.clone(), current_version, channel, "")? {
        CheckResult::Available { manifest }
        | CheckResult::Skipped { manifest }
        | CheckResult::Withheld { manifest, .. } => manifest,
        CheckResult::UpToDate { .. } => manifest,
    };
    if manifest.size > 0 && manifest.size != package_bytes.len() as u64 {
        return Err(UpdateError::InvalidManifest(format!(
            "离线更新包大小不匹配（清单声明 {} 字节，实际 {} 字节）",
            manifest.size,
            package_bytes.len()
        )));
    }
    let actual = verify_sha256_hex(package_bytes, &manifest.sha256)?;
    verify_ed25519(public_key_b64, package_bytes, &manifest.signature)?;
    Ok(OfflinePackageCheck {
        manifest,
        sha256: actual,
    })
}

/// Result of a verified download (UPD-05 / UPD-06 / UPD-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedUpdate {
    pub path: PathBuf,
    pub bytes: u64,
    pub sha256: String,
}

pub struct DownloadSpec<'a> {
    pub url: &'a str,
    pub dest: &'a Path,
    pub expected_sha256: &'a str,
    pub signature_b64: &'a str,
    pub public_key_b64: &'a str,
    pub net: &'a UpdateNetConfig,
    pub cancel: Option<&'a AtomicBool>,
}

/// Download an installer to `dest`, streaming chunks to a `.part` file while
/// reporting progress via `progress(downloaded, total)`. After the download the
/// SHA-256 and Ed25519 signature are verified; any failure deletes the partial
/// file so a failed update never leaves junk behind (UPD-10).
pub fn download_and_verify(
    spec: &DownloadSpec<'_>,
    progress: &mut dyn FnMut(u64, Option<u64>),
) -> Result<DownloadedUpdate, UpdateError> {
    validate_update_url(spec.url)?;
    if spec.signature_b64.trim().is_empty() {
        return Err(UpdateError::SignatureInvalid(
            "清单缺少 signature 字段，已拒绝安装未签名更新包".into(),
        ));
    }
    // Validate the expected hash shape before touching the network.
    let expected_sha = spec.expected_sha256.trim().to_ascii_lowercase();
    if expected_sha.len() != 64 || !expected_sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(UpdateError::InvalidManifest(
            "清单 sha256 不是 64 位十六进制字符串".into(),
        ));
    }
    let client = build_client(spec.net, Duration::from_secs(600))?;
    let mut resp = client
        .get(spec.url)
        .send()
        .map_err(|e| UpdateError::Network(format!("下载 `{}` 失败：{e}", spec.url)))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(UpdateError::HttpStatus(
            status.as_u16(),
            format!("下载 {} 失败", spec.url),
        ));
    }
    let total = resp.content_length().filter(|n| *n > 0);

    if let Some(parent) = spec.dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| UpdateError::Io(format!("无法创建下载目录 {}：{e}", parent.display())))?;
    }
    let part = part_path(spec.dest);
    let mut file = File::create(&part)
        .map_err(|e| UpdateError::Io(format!("无法创建临时文件 {}：{e}", part.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let cleanup = |path: &Path| {
        let _ = fs::remove_file(path);
    };
    progress(0, total);
    loop {
        if spec
            .cancel
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            drop(file);
            cleanup(&part);
            return Err(UpdateError::Cancelled);
        }
        let n = match resp.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                drop(file);
                cleanup(&part);
                return Err(UpdateError::Network(format!("下载中断：{e}")));
            }
        };
        if let Err(e) = file.write_all(&buf[..n]) {
            drop(file);
            cleanup(&part);
            return Err(UpdateError::Io(format!("写入更新包失败：{e}")));
        }
        hasher.update(&buf[..n]);
        downloaded += n as u64;
        progress(downloaded, total);
    }
    if let Err(e) = file.flush() {
        drop(file);
        cleanup(&part);
        return Err(UpdateError::Io(format!("刷新更新包失败：{e}")));
    }
    drop(file);
    let actual = hex::encode(hasher.finalize());
    if actual != expected_sha {
        cleanup(&part);
        return Err(UpdateError::ChecksumMismatch {
            expected: expected_sha,
            actual,
        });
    }
    let bytes = match fs::read(&part) {
        Ok(bytes) => bytes,
        Err(e) => {
            cleanup(&part);
            return Err(UpdateError::Io(format!("读取临时更新包失败：{e}")));
        }
    };
    if let Err(err) = verify_ed25519(spec.public_key_b64, &bytes, spec.signature_b64) {
        cleanup(&part);
        return Err(err);
    }
    drop(bytes);
    if spec.dest.exists() {
        let _ = fs::remove_file(spec.dest);
    }
    fs::rename(&part, spec.dest).map_err(|e| {
        cleanup(&part);
        UpdateError::Io(format!("无法保存更新包到 {}：{e}", spec.dest.display()))
    })?;
    Ok(DownloadedUpdate {
        path: spec.dest.to_path_buf(),
        bytes: downloaded,
        sha256: actual,
    })
}

/// UPD-16: verify an already-written package (for example a package
/// reconstructed from a delta patch) against the manifest SHA-256 + Ed25519
/// signature. On failure the file is removed.
pub fn verify_downloaded_file(
    path: &Path,
    expected_sha256: &str,
    signature_b64: &str,
    public_key_b64: &str,
) -> Result<DownloadedUpdate, UpdateError> {
    if signature_b64.trim().is_empty() {
        let _ = fs::remove_file(path);
        return Err(UpdateError::SignatureInvalid(
            "清单缺少 signature 字段，已拒绝安装未签名更新包".into(),
        ));
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return Err(UpdateError::Io(format!(
                "读取重建更新包 {} 失败：{err}",
                path.display()
            )));
        }
    };
    let actual = match verify_sha256_hex(&bytes, expected_sha256) {
        Ok(actual) => actual,
        Err(err) => {
            let _ = fs::remove_file(path);
            return Err(err);
        }
    };
    if let Err(err) = verify_ed25519(public_key_b64, &bytes, signature_b64) {
        let _ = fs::remove_file(path);
        return Err(err);
    }
    Ok(DownloadedUpdate {
        path: path.to_path_buf(),
        bytes: bytes.len() as u64,
        sha256: actual,
    })
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

/// Filename used when saving a downloaded installer for `manifest`.
pub fn installer_file_name(manifest: &ReleaseManifest, download_url: &str) -> String {
    for candidate in [download_url, manifest.url.as_str()] {
        if let Ok(url) = Url::parse(candidate) {
            if let Some(name) = url
                .path_segments()
                .and_then(|mut s| s.next_back())
                .map(str::to_string)
                .filter(|n| !n.is_empty())
            {
                let safe: String = name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
                    .collect();
                if !safe.is_empty() {
                    return safe;
                }
            }
        }
    }
    format!("Apilogue-{}-update.bin", manifest.version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::KeyPair;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::thread;

    fn generate_keypair() -> (String, ring::signature::Ed25519KeyPair) {
        let rng = ring::rand::SystemRandom::new();
        let pkcs8 = ring::signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let pair = ring::signature::Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let pub_b64 =
            base64::engine::general_purpose::STANDARD.encode(pair.public_key().as_ref());
        (pub_b64, pair)
    }

    fn serve_http(body: Vec<u8>, status: &'static str, content_type: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    if line == "\r\n" || line == "\n" {
                        break;
                    }
                }
                let mut out = stream;
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = out.write_all(head.as_bytes());
                let _ = out.write_all(&body);
            }
        });
        format!("http://{addr}/latest.json")
    }

    #[test]
    fn manifest_parsing_versions_skip_and_downgrade_are_enforced() {
        let sha = sha256_hex(b"payload");
        let json = format!(
            r#"{{"schema":1,"channel":"stable","version":"v0.7.0","release_date":"2026-12-26","security":true,"notes":"更新说明","url":"https://example.com/a.exe","size":7,"sha256":"{}","signature":"sig"}}"#,
            sha.to_uppercase()
        );
        let manifest = parse_manifest(&json).unwrap();
        assert_eq!(manifest.version, "0.7.0");
        assert_eq!(manifest.sha256, sha);
        assert!(manifest.security);
        assert_eq!(
            compare_versions("0.6.2", "0.7.0").unwrap(),
            VersionRelation::Newer
        );
        assert_eq!(
            compare_versions("0.7.0", "0.7.0").unwrap(),
            VersionRelation::Same
        );
        assert_eq!(
            compare_versions("0.8.0", "0.7.0").unwrap(),
            VersionRelation::Older
        );
        let available =
            evaluate_manifest(manifest.clone(), "0.6.2", "stable", "").unwrap();
        assert!(matches!(available, CheckResult::Available { .. }));
        let skipped =
            evaluate_manifest(manifest.clone(), "0.6.2", "stable", "0.7.0").unwrap();
        assert!(matches!(skipped, CheckResult::Skipped { .. }));
        let up_to_date =
            evaluate_manifest(manifest.clone(), "0.7.0", "stable", "").unwrap();
        assert!(matches!(up_to_date, CheckResult::UpToDate { .. }));
        let err = evaluate_manifest(manifest.clone(), "0.8.0", "stable", "").unwrap_err();
        assert!(matches!(err, UpdateError::Downgrade { .. }));
        let wrong_channel = evaluate_manifest(manifest.clone(), "0.6.2", "beta", "").unwrap_err();
        assert!(matches!(wrong_channel, UpdateError::InvalidManifest(_)));
        // UPD-17: staged rollout parsing, deterministic buckets and filtering.
        let mut rolled = manifest.clone();
        rolled.rollout = Some(RolloutInfo {
            percentage: 50,
            salt: "wave-1".into(),
        });
        let parsed_rollout = parse_manifest(
            &serde_json::to_string(&rolled).unwrap(),
        )
        .unwrap();
        assert_eq!(
            parsed_rollout.rollout.as_ref().unwrap().percentage,
            50
        );
        let mut invalid_rollout = manifest.clone();
        invalid_rollout.rollout = Some(RolloutInfo {
            percentage: 101,
            salt: String::new(),
        });
        assert!(matches!(
            parse_manifest(&serde_json::to_string(&invalid_rollout).unwrap()).unwrap_err(),
            UpdateError::InvalidManifest(_)
        ));
        let bucket = rollout_bucket("install-device-a", "0.7.0", "wave-1");
        assert_eq!(
            bucket,
            rollout_bucket(" install-device-a ", "v0.7.0", " wave-1 ")
        );
        assert!(bucket < 100);
        let mut edge = manifest.clone();
        edge.rollout = Some(RolloutInfo {
            percentage: bucket,
            salt: "wave-1".into(),
        });
        let withheld = evaluate_manifest_for_device(
            edge.clone(),
            "0.6.2",
            "stable",
            "",
            "install-device-a",
        )
        .unwrap();
        assert!(matches!(
            withheld,
            CheckResult::Withheld {
                percentage,
                bucket: got,
                ..
            } if percentage == bucket && got == bucket
        ));
        edge.rollout = Some(RolloutInfo {
            percentage: bucket + 1,
            salt: "wave-1".into(),
        });
        let eligible = evaluate_manifest_for_device(
            edge.clone(),
            "0.6.2",
            "stable",
            "",
            "install-device-a",
        )
        .unwrap();
        assert!(matches!(eligible, CheckResult::Available { .. }));
        edge.rollout = Some(RolloutInfo {
            percentage: 0,
            salt: String::new(),
        });
        assert!(matches!(
            evaluate_manifest_for_device(edge.clone(), "0.6.2", "stable", "", "install-device-a")
                .unwrap(),
            CheckResult::Withheld { .. }
        ));
        edge.rollout = Some(RolloutInfo {
            percentage: 100,
            salt: String::new(),
        });
        assert!(matches!(
            evaluate_manifest_for_device(edge.clone(), "0.6.2", "stable", "", "install-device-a")
                .unwrap(),
            CheckResult::Available { .. }
        ));
        // Explicitly skipped still wins over rollout withholding.
        edge.rollout = Some(RolloutInfo {
            percentage: 0,
            salt: String::new(),
        });
        assert!(matches!(
            evaluate_manifest_for_device(edge, "0.6.2", "stable", "0.7.0", "install-device-a")
                .unwrap(),
            CheckResult::Skipped { .. }
        ));
        assert!(matches!(
            parse_manifest(r#"{"version":"0.7.0","url":"https://x/a","sha256":"abc"}"#).unwrap_err(),
            UpdateError::InvalidManifest(_)
        ));
        assert!(matches!(
            parse_manifest(r#"{"schema":9,"version":"0.7.0","url":"https://x/a","sha256":""}"#)
                .unwrap_err(),
            UpdateError::InvalidManifest(_)
        ));
    }

    #[test]
    fn download_verifies_hash_signature_cancel_and_downgrade_urls() {
        let (pub_b64, pair) = generate_keypair();
        let payload = b"apilogue-installer-payload".to_vec();
        let sha = sha256_hex(&payload);
        let sig = base64::engine::general_purpose::STANDARD.encode(pair.sign(&payload).as_ref());
        let body = payload.clone();
        let url = serve_http(body, "200 OK", "application/octet-stream");
        let dir = std::env::temp_dir().join(format!(
            "apilogue-update-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("pkg.bin");
        let net = UpdateNetConfig::default();
        let mut seen = Vec::new();
        let spec = DownloadSpec {
            url: &url,
            dest: &dest,
            expected_sha256: &sha,
            signature_b64: &sig,
            public_key_b64: &pub_b64,
            net: &net,
            cancel: None,
        };
        let done = download_and_verify(&spec, &mut |got, total| seen.push((got, total))).unwrap();
        assert_eq!(done.bytes, payload.len() as u64);
        assert_eq!(fs::read(&dest).unwrap(), payload);
        assert!(seen.len() >= 2);
        assert_eq!(seen.last().unwrap().0, payload.len() as u64);
        assert_eq!(seen.last().unwrap().1, Some(payload.len() as u64));

        // Wrong hash removes the partial file and reports a checksum error.
        let bad = "0".repeat(64);
        let body = payload.clone();
        let url2 = serve_http(body, "200 OK", "application/octet-stream");
        let dest2 = dir.join("bad.bin");
        let spec2 = DownloadSpec {
            url: &url2,
            dest: &dest2,
            expected_sha256: &bad,
            signature_b64: &sig,
            public_key_b64: &pub_b64,
            net: &net,
            cancel: None,
        };
        let err = download_and_verify(&spec2, &mut |_, _| {}).unwrap_err();
        assert!(matches!(err, UpdateError::ChecksumMismatch { .. }));
        assert!(!dest2.exists());
        assert!(!part_path(&dest2).exists());

        // Wrong signature removes the partial file.
        let body = payload.clone();
        let url3 = serve_http(body, "200 OK", "application/octet-stream");
        let dest3 = dir.join("badsig.bin");
        let wrong_sig = base64::engine::general_purpose::STANDARD.encode([0u8; 64]);
        let spec3 = DownloadSpec {
            url: &url3,
            dest: &dest3,
            expected_sha256: &sha,
            signature_b64: &wrong_sig,
            public_key_b64: &pub_b64,
            net: &net,
            cancel: None,
        };
        let err = download_and_verify(&spec3, &mut |_, _| {}).unwrap_err();
        assert!(matches!(err, UpdateError::SignatureInvalid(_)));
        assert!(!dest3.exists());

        // Cancellation cleans up and returns Cancelled.
        let body = payload.clone();
        let url4 = serve_http(body, "200 OK", "application/octet-stream");
        let dest4 = dir.join("cancel.bin");
        let cancel = AtomicBool::new(true);
        let spec4 = DownloadSpec {
            url: &url4,
            dest: &dest4,
            expected_sha256: &sha,
            signature_b64: &sig,
            public_key_b64: &pub_b64,
            net: &net,
            cancel: Some(&cancel),
        };
        assert_eq!(
            download_and_verify(&spec4, &mut |_, _| {}).unwrap_err(),
            UpdateError::Cancelled
        );
        assert!(!dest4.exists());

        // HTTPS is required for remote hosts.
        assert!(matches!(
            validate_update_url("http://example.com/update.exe").unwrap_err(),
            UpdateError::InsecureUrl(_)
        ));
        assert!(validate_update_url("https://example.com/update.exe").is_ok());
        assert!(validate_update_url("http://127.0.0.1:1/latest.json").is_ok());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn manifest_parses_optional_english_release_notes() {
        let json = r#"{
            "schema": 1,
            "channel": "stable",
            "version": "0.7.0",
            "notes": "中文说明",
            "notes_en": "English notes",
            "url": "https://example.com/Apilogue-0.7.0.exe",
            "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        }"#;
        let manifest = parse_manifest(json).unwrap();
        assert_eq!(manifest.notes, "中文说明");
        assert_eq!(manifest.notes_en, "English notes");
        // Older manifests without notes_en still parse.
        let legacy = parse_manifest(&json.replace("\"notes_en\": \"English notes\",", "")).unwrap();
        assert!(legacy.notes_en.is_empty());
    }

    #[test]
    fn manifest_fetch_and_mirror_resolution_honor_network_config() {
        let manifest = ReleaseManifest {
            schema: 1,
            channel: Some("stable".into()),
            version: "0.7.0".into(),
            release_date: "2026-12-26".into(),
            security: false,
            notes: "notes".into(),
            notes_en: String::new(),
            url: "https://github.com/await-ll/Apilogue/releases/download/v0.7.0/Apilogue-0.7.0.exe"
                .into(),
            size: 10,
            sha256: "a".repeat(64),
            signature: "sig".into(),
            rollout: None,
            delta: None,
        };
        let json = serde_json::to_vec(&manifest).unwrap();
        let url = serve_http(json, "200 OK", "application/json");
        let fetched = fetch_manifest(&url, &UpdateNetConfig::default()).unwrap();
        assert_eq!(fetched.version, "0.7.0");
        assert_eq!(
            resolve_download_url(&url, &manifest, "https://mirror.example/apilogue/").unwrap(),
            "https://mirror.example/apilogue/Apilogue-0.7.0.exe"
        );
        // Relative manifest URL resolves against the manifest location.
        let relative = ReleaseManifest {
            url: "files/Apilogue.exe".into(),
            ..manifest.clone()
        };
        assert_eq!(
            resolve_download_url("https://example.com/releases/latest.json", &relative, "")
                .unwrap(),
            "https://example.com/releases/files/Apilogue.exe"
        );
        assert_eq!(
            installer_file_name(&manifest, &manifest.url),
            "Apilogue-0.7.0.exe"
        );

        // Invalid CA path surfaces a readable Config error.
        let bad_net = UpdateNetConfig {
            ca_cert_path: Some("Z:/missing/ca.pem".into()),
            ..Default::default()
        };
        assert!(matches!(
            fetch_manifest(&url, &bad_net).unwrap_err(),
            UpdateError::Config(_)
        ));
        // Direct / proxy fields are accepted when the underlying config is valid.
        assert!(build_client(
            &UpdateNetConfig {
                direct: true,
                ..Default::default()
            },
            Duration::from_secs(1)
        )
        .is_ok());
        assert!(matches!(
            build_client(
                &UpdateNetConfig {
                    proxy: Some("http://127.0.0.1:7890".into()),
                    ..Default::default()
                },
                Duration::from_secs(1)
            ),
            Ok(_)
        ));
        assert!(matches!(
            build_client(
                &UpdateNetConfig {
                    proxy: Some("not a proxy".into()),
                    ..Default::default()
                },
                Duration::from_secs(1)
            )
            .unwrap_err(),
            UpdateError::Config(_)
        ));
    }

    #[test]
    fn offline_update_package_enforces_checksum_signature_and_version() {
        use base64::Engine as _;
        use ring::rand::SystemRandom;
        use ring::signature::{Ed25519KeyPair, KeyPair};

        let rng = SystemRandom::new();
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let keypair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let public_b64 = base64::engine::general_purpose::STANDARD
            .encode(keypair.public_key().as_ref());
        let payload = b"OFFLINE-UPDATE-PACKAGE-BYTES";
        let sha = sha256_hex(payload);
        let sig_b64 = base64::engine::general_purpose::STANDARD
            .encode(keypair.sign(payload).as_ref());
        let manifest_text = serde_json::json!({
            "schema": 1,
            "channel": "stable",
            "version": "0.9.0",
            "release_date": "2026-12-30",
            "security": false,
            "notes": "offline package",
            "url": "https://updates.example/Apilogue-0.9.0.zip",
            "size": payload.len(),
            "sha256": sha,
            "signature": sig_b64,
        })
        .to_string();

        let check = verify_offline_update_package(
            &manifest_text,
            payload,
            "0.6.2",
            "stable",
            &public_b64,
        )
        .unwrap();
        assert_eq!(check.manifest.version, "0.9.0");
        assert_eq!(check.sha256, sha);
        // Same version re-install and skipped-manifest interplay are accepted.
        assert!(verify_offline_update_package(
            &manifest_text,
            payload,
            "0.9.0",
            "stable",
            &public_b64
        )
        .is_ok());

        // Tampered bytes -> checksum mismatch.
        let mut tampered = payload.to_vec();
        tampered[0] ^= 0xff;
        assert!(matches!(
            verify_offline_update_package(
                &manifest_text,
                &tampered,
                "0.6.2",
                "stable",
                &public_b64
            ),
            Err(UpdateError::ChecksumMismatch { .. })
        ));
        // Wrong size -> manifest size mismatch before hashing.
        assert!(matches!(
            verify_offline_update_package(
                &manifest_text,
                &payload[..5],
                "0.6.2",
                "stable",
                &public_b64
            ),
            Err(UpdateError::InvalidManifest(_))
        ));
        // Wrong public key -> signature invalid (checksum still passes).
        let other_pkcs8 = Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let other = Ed25519KeyPair::from_pkcs8(other_pkcs8.as_ref()).unwrap();
        let other_pub = base64::engine::general_purpose::STANDARD
            .encode(other.public_key().as_ref());
        assert!(matches!(
            verify_offline_update_package(
                &manifest_text,
                payload,
                "0.6.2",
                "stable",
                &other_pub
            ),
            Err(UpdateError::SignatureInvalid(_))
        ));
        // Downgrade rejected.
        assert!(matches!(
            verify_offline_update_package(
                &manifest_text,
                payload,
                "1.0.0",
                "stable",
                &public_b64
            ),
            Err(UpdateError::Downgrade { .. })
        ));
        // Channel mismatch rejected.
        assert!(matches!(
            verify_offline_update_package(
                &manifest_text,
                payload,
                "0.6.2",
                "beta",
                &public_b64
            ),
            Err(UpdateError::InvalidManifest(_))
        ));
    }
}
