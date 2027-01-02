//! IO-10: ZIP configuration data package (`manifest.json` + `collections/` +
//! `environments/` + `globals.json` + `settings.json` + optional `history.json`).
//!
//! The ZIP container is written / read directly (deflate + CRC32) so no extra
//! archive dependency is needed; every entry is checksummed in the manifest
//! with SHA-256 and the reconstructed bundle still goes through the regular
//! [`crate::parse_bundle_json`] validation pipeline.

use crate::bundle::{
    bundle_checksum, parse_bundle_json, sign_bundle_checksum, verify_bundle_signature, BundleSignature,
    BUNDLE_FORMAT, BUNDLE_SCHEMA_VERSION, BUNDLE_VERSION,
};
use crate::{
    BundleData, BundleSettings, CollectionData, DocCommentData, EnvironmentData, HistoryEntry,
    SseSavedRequestData, VariableData, WebSocketSavedRequestData,
};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};

pub const BUNDLE_ZIP_FORMAT: &str = "apilogue-bundle-zip";
pub const BUNDLE_ZIP_VERSION: u32 = 1;
const MANIFEST_FILE: &str = "manifest.json";
const MAX_ZIP_ENTRIES: usize = 10_000;
const MAX_ZIP_ENTRY_BYTES: usize = 128 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ZipManifest {
    format: String,
    version: u32,
    schema_version: u32,
    app_version: String,
    exported_at: u64,
    includes: ZipIncludes,
    #[serde(default)]
    checksums: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signature: Option<BundleSignature>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct ZipIncludes {
    history: bool,
    credentials: bool,
    collections: Vec<String>,
    environments: Vec<String>,
    globals: bool,
    settings: bool,
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn sanitize_component(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
        if out.len() >= 60 {
            break;
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn stable_json_bytes<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    crate::stable_pretty_json(value).map(|text| text.into_bytes())
}

/// Whether `bytes` look like a ZIP archive (`PK\x03\x04` local header or
/// `PK\x05\x06` empty archive signature).
pub fn is_zip_bundle(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

/// Serialize a bundle as a ZIP data package (IO-10).
pub fn bundle_to_zip(bundle: &BundleData) -> Result<Vec<u8>, String> {
    bundle_to_zip_with_signature(bundle, None)
}

/// Serialize a ZIP data package, optionally signing its reconstructed payload
/// checksum with an Ed25519 PKCS#8 Base64 key.
pub fn bundle_to_zip_with_signature(
    bundle: &BundleData,
    signing_key_pkcs8_base64: Option<&str>,
) -> Result<Vec<u8>, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (idx, collection) in bundle.collections.iter().enumerate() {
        let name = format!(
            "collections/{:04}-{}.json",
            idx + 1,
            sanitize_component(&collection.id, "collection")
        );
        files.push((name, stable_json_bytes(collection)?));
    }
    for (idx, environment) in bundle.environments.iter().enumerate() {
        let name = format!(
            "environments/{:04}-{}.json",
            idx + 1,
            sanitize_component(&environment.id, "environment")
        );
        files.push((name, stable_json_bytes(environment)?));
    }
    files.push(("globals.json".into(), stable_json_bytes(&bundle.globals)?));
    files.push((
        "settings.json".into(),
        stable_json_bytes(&bundle.settings)?,
    ));
    if bundle.includes_history {
        files.push(("history.json".into(), stable_json_bytes(&bundle.history)?));
    }
    if !bundle.websocket_saved.is_empty() {
        files.push((
            "websocket_saved.json".into(),
            stable_json_bytes(&bundle.websocket_saved)?,
        ));
    }
    if !bundle.sse_saved.is_empty() {
        files.push((
            "sse_saved.json".into(),
            stable_json_bytes(&bundle.sse_saved)?,
        ));
    }
    if !bundle.doc_comments.is_empty() {
        files.push((
            "doc_comments.json".into(),
            stable_json_bytes(&bundle.doc_comments)?,
        ));
    }
    let checksums: BTreeMap<String, String> = files
        .iter()
        .map(|(name, bytes)| (name.clone(), sha256_hex(bytes)))
        .collect();
    let signature = match signing_key_pkcs8_base64
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        Some(key) => {
            let mut normalized = bundle.clone();
            normalized.format = BUNDLE_FORMAT.into();
            normalized.version = BUNDLE_VERSION;
            normalized.schema_version = BUNDLE_SCHEMA_VERSION;
            normalized.checksum.clear();
            normalized.signature = None;
            normalized.validation_notes.clear();
            let checksum = bundle_checksum(&normalized);
            Some(sign_bundle_checksum(&checksum, key)?)
        }
        None => None,
    };
    let manifest = ZipManifest {
        format: BUNDLE_ZIP_FORMAT.into(),
        version: BUNDLE_ZIP_VERSION,
        schema_version: BUNDLE_SCHEMA_VERSION,
        app_version: bundle.app_version.clone(),
        exported_at: bundle.exported_at,
        includes: ZipIncludes {
            history: bundle.includes_history,
            credentials: bundle.includes_credentials,
            collections: bundle
                .collections
                .iter()
                .map(|collection| collection.id.clone())
                .collect(),
            environments: bundle
                .environments
                .iter()
                .map(|environment| environment.id.clone())
                .collect(),
            globals: true,
            settings: true,
        },
        checksums,
        signature,
    };
    let manifest_bytes = stable_json_bytes(&manifest)?;
    files.insert(0, (MANIFEST_FILE.into(), manifest_bytes));
    write_zip(&files)
}

/// Parse and validate a ZIP configuration data package. Entry checksums are
/// verified against `manifest.json`, then the reconstructed bundle is run
/// through the normal schema / checksum / non-empty validation.
pub fn parse_bundle_zip(bytes: &[u8]) -> Result<BundleData, String> {
    let entries = read_zip(bytes)?;
    let manifest_bytes = entries
        .get(MANIFEST_FILE)
        .ok_or_else(|| "ZIP 数据包缺少 manifest.json".to_string())?;
    let manifest: ZipManifest = serde_json::from_slice(manifest_bytes)
        .map_err(|err| format!("ZIP 数据包 manifest.json 无效：{err}"))?;
    if manifest.format != BUNDLE_ZIP_FORMAT {
        return Err(format!(
            "ZIP 数据包 manifest.json 的 format 应为 \"{BUNDLE_ZIP_FORMAT}\"（实际为 \"{}\"）",
            manifest.format
        ));
    }
    if manifest.version == 0 || manifest.version > BUNDLE_ZIP_VERSION {
        return Err(if manifest.version > BUNDLE_ZIP_VERSION {
            format!(
                "ZIP 数据包版本 {} 高于当前支持版本 {}，请升级 Apilogue 后再导入",
                manifest.version, BUNDLE_ZIP_VERSION
            )
        } else {
            "ZIP 数据包 version 必须从 1 开始".into()
        });
    }
    if manifest.schema_version != BUNDLE_SCHEMA_VERSION {
        return Err(if manifest.schema_version > BUNDLE_SCHEMA_VERSION {
            format!(
                "ZIP 数据包 schema 版本 {} 高于当前支持版本 {}，请升级 Apilogue 后再导入",
                manifest.schema_version, BUNDLE_SCHEMA_VERSION
            )
        } else {
            format!(
                "不支持的旧版 ZIP 数据包 schema v{}（当前仅支持 v{}）",
                manifest.schema_version, BUNDLE_SCHEMA_VERSION
            )
        });
    }
    if manifest.checksums.is_empty() {
        return Err("ZIP 数据包 manifest.json 缺少 checksums 校验和".into());
    }
    let data_files: BTreeMap<&str, &Vec<u8>> = entries
        .iter()
        .filter(|(name, _)| name.as_str() != MANIFEST_FILE)
        .map(|(name, bytes)| (name.as_str(), bytes))
        .collect();
    for (name, content) in &data_files {
        let expected = manifest
            .checksums
            .get(*name)
            .ok_or_else(|| format!("ZIP 数据包 manifest.json 未列出文件 `{name}` 的校验和"))?;
        let actual = sha256_hex(content);
        if actual != *expected {
            return Err(format!(
                "ZIP 数据包文件 `{name}` 校验和不匹配（SHA-256 校验失败：manifest 为 {}…，实际为 {}…），文件可能已损坏或被修改",
                &expected[..expected.len().min(12)],
                &actual[..actual.len().min(12)]
            ));
        }
    }
    for name in manifest.checksums.keys() {
        if !data_files.contains_key(name.as_str()) {
            return Err(format!(
                "ZIP 数据包 manifest.json 引用了不存在的文件 `{name}`"
            ));
        }
    }

    let parse_json = |name: &str| -> Result<&[u8], String> {
        entries
            .get(name)
            .map(|bytes| bytes.as_slice())
            .ok_or_else(|| format!("ZIP 数据包缺少 `{name}`"))
    };
    let settings: BundleSettings = serde_json::from_slice(parse_json("settings.json")?)
        .map_err(|err| format!("ZIP 数据包 settings.json 无效：{err}"))?;
    let globals: Vec<VariableData> = serde_json::from_slice(parse_json("globals.json")?)
        .map_err(|err| format!("ZIP 数据包 globals.json 无效：{err}"))?;
    let history: Vec<HistoryEntry> = if entries.contains_key("history.json") {
        serde_json::from_slice(parse_json("history.json")?)
            .map_err(|err| format!("ZIP 数据包 history.json 无效：{err}"))?
    } else {
        Vec::new()
    };
    let websocket_saved: Vec<WebSocketSavedRequestData> =
        if entries.contains_key("websocket_saved.json") {
            serde_json::from_slice(parse_json("websocket_saved.json")?)
                .map_err(|err| format!("ZIP 数据包 websocket_saved.json 无效：{err}"))?
        } else {
            Vec::new()
        };
    let sse_saved: Vec<SseSavedRequestData> = if entries.contains_key("sse_saved.json") {
        serde_json::from_slice(parse_json("sse_saved.json")?)
            .map_err(|err| format!("ZIP 数据包 sse_saved.json 无效：{err}"))?
    } else {
        Vec::new()
    };
    let doc_comments: Vec<DocCommentData> = if entries.contains_key("doc_comments.json") {
        serde_json::from_slice(parse_json("doc_comments.json")?)
            .map_err(|err| format!("ZIP 数据包 doc_comments.json 无效：{err}"))?
    } else {
        Vec::new()
    };
    let mut collections: Vec<CollectionData> = Vec::new();
    let mut collection_names: Vec<&str> = data_files
        .keys()
        .filter(|name| name.starts_with("collections/") && name.ends_with(".json"))
        .map(|name| *name)
        .collect();
    collection_names.sort();
    for name in collection_names {
        let bytes = data_files
            .get(name)
            .ok_or_else(|| format!("ZIP 数据包缺少 `{name}`"))?;
        let collection: CollectionData = serde_json::from_slice(bytes)
            .map_err(|err| format!("ZIP 数据包 {name} 无效：{err}"))?;
        collections.push(collection);
    }
    let mut environments: Vec<EnvironmentData> = Vec::new();
    let mut environment_names: Vec<&str> = data_files
        .keys()
        .filter(|name| name.starts_with("environments/") && name.ends_with(".json"))
        .map(|name| *name)
        .collect();
    environment_names.sort();
    for name in environment_names {
        let bytes = data_files
            .get(name)
            .ok_or_else(|| format!("ZIP 数据包缺少 `{name}`"))?;
        let environment: EnvironmentData = serde_json::from_slice(bytes)
            .map_err(|err| format!("ZIP 数据包 {name} 无效：{err}"))?;
        environments.push(environment);
    }
    // Reject unknown top-level files so a mismatched archive is not silently
    // partially imported.
    for name in data_files.keys() {
        let known = *name == "globals.json"
            || *name == "settings.json"
            || *name == "history.json"
            || *name == "websocket_saved.json"
            || *name == "sse_saved.json"
            || *name == "doc_comments.json"
            || (name.starts_with("collections/") && name.ends_with(".json"))
            || (name.starts_with("environments/") && name.ends_with(".json"));
        if !known {
            return Err(format!("ZIP 数据包包含未知文件 `{name}`"));
        }
    }
    let bundle = BundleData {
        format: BUNDLE_FORMAT.into(),
        version: BUNDLE_VERSION,
        schema_version: BUNDLE_SCHEMA_VERSION,
        checksum: String::new(),
        app_version: manifest.app_version,
        exported_at: manifest.exported_at,
        includes_history: manifest.includes.history,
        includes_credentials: manifest.includes.credentials,
        collections,
        environments,
        globals,
        settings,
        history,
        websocket_saved,
        sse_saved,
        doc_comments,
        signature: None,
        validation_notes: Vec::new(),
    };
    // Recompute the canonical bundle checksum and reuse the standard parser for
    // non-empty / schema / checksum validation.
    let mut normalized = bundle;
    normalized.checksum = bundle_checksum(&normalized);
    let text = crate::stable_pretty_json(&normalized)
        .map_err(|err| format!("ZIP 数据包重建失败：{err}"))?;
    let mut parsed = parse_bundle_json(&text)?;
    if let Some(signature) = manifest.signature {
        verify_bundle_signature(&parsed.checksum, &signature)
            .map_err(|err| format!("ZIP 数据包来源签名校验失败：{err}"))?;
        parsed.signature = Some(signature);
    }
    Ok(parsed)
}

fn write_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

fn deflate_bytes(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .map_err(|err| format!("ZIP 压缩失败：{err}"))?;
    encoder
        .finish()
        .map_err(|err| format!("ZIP 压缩失败：{err}"))
}

/// Minimal ZIP writer (deflate method 8, UTF-8 names, fixed DOS timestamp).
fn write_zip(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    if files.len() > u16::MAX as usize {
        return Err("ZIP 数据包文件数量超出上限".into());
    }
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in files {
        if name.is_empty() || name.len() > u16::MAX as usize {
            return Err(format!("ZIP 条目名称无效：`{name}`"));
        }
        if data.len() > u32::MAX as usize {
            return Err(format!("ZIP 条目 `{name}` 超出 4 GiB 上限"));
        }
        let compressed = deflate_bytes(data)?;
        if compressed.len() > u32::MAX as usize {
            return Err(format!("ZIP 条目 `{name}` 压缩后超出 4 GiB 上限"));
        }
        let crc = crc32fast::hash(data);
        let local_offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        // Local file header.
        write_u32(&mut out, 0x0403_4b50);
        write_u16(&mut out, 20);
        write_u16(&mut out, 0x0800); // UTF-8 names
        write_u16(&mut out, 8); // deflate
        write_u16(&mut out, 0); // mod time
        write_u16(&mut out, 0x0021); // 1980-01-01
        write_u32(&mut out, crc);
        write_u32(&mut out, compressed.len() as u32);
        write_u32(&mut out, data.len() as u32);
        write_u16(&mut out, name_bytes.len() as u16);
        write_u16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);
        // Central directory entry.
        write_u32(&mut central, 0x0201_4b50);
        write_u16(&mut central, 20);
        write_u16(&mut central, 20);
        write_u16(&mut central, 0x0800);
        write_u16(&mut central, 8);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0x0021);
        write_u32(&mut central, crc);
        write_u32(&mut central, compressed.len() as u32);
        write_u32(&mut central, data.len() as u32);
        write_u16(&mut central, name_bytes.len() as u16);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u16(&mut central, 0);
        write_u32(&mut central, 0);
        write_u32(&mut central, local_offset);
        central.extend_from_slice(name_bytes);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    // End of central directory.
    write_u32(&mut out, 0x0605_4b50);
    write_u16(&mut out, 0);
    write_u16(&mut out, 0);
    write_u16(&mut out, files.len() as u16);
    write_u16(&mut out, files.len() as u16);
    write_u32(&mut out, central_size);
    write_u32(&mut out, central_offset);
    write_u16(&mut out, 0);
    Ok(out)
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, String> {
    let bytes = data
        .get(offset..offset + 2)
        .ok_or_else(|| "ZIP 文件被截断".to_string())?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, String> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| "ZIP 文件被截断".to_string())?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn validate_entry_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.len() > 255
    {
        return Err(format!("ZIP 条目路径不安全：`{name}`"));
    }
    for segment in name.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(format!("ZIP 条目路径不安全：`{name}`"));
        }
    }
    Ok(())
}

/// Minimal ZIP reader supporting stored (0) and deflate (8) entries, with
/// path-safety, CRC32 and size / entry-count limits.
fn read_zip(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    if bytes.len() < 22 {
        return Err("ZIP 数据包过短或不是有效的 ZIP 文件".into());
    }
    let search_start = bytes.len().saturating_sub(22 + u16::MAX as usize);
    let mut eocd = None;
    for pos in (search_start..=bytes.len() - 22).rev() {
        if bytes[pos..pos + 4] == [0x50, 0x4b, 0x05, 0x06] {
            let comment_len = read_u16(bytes, pos + 20)? as usize;
            if pos + 22 + comment_len == bytes.len() {
                eocd = Some(pos);
                break;
            }
        }
    }
    let eocd = eocd.ok_or_else(|| "ZIP 数据包缺少中央目录结束记录（文件可能损坏）".to_string())?;
    let disk = read_u16(bytes, eocd + 4)?;
    let cd_disk = read_u16(bytes, eocd + 6)?;
    let entries_on_disk = read_u16(bytes, eocd + 8)? as usize;
    let total_entries = read_u16(bytes, eocd + 10)? as usize;
    if disk != 0 || cd_disk != 0 || entries_on_disk != total_entries {
        return Err("不支持分卷 ZIP 数据包".into());
    }
    if total_entries > MAX_ZIP_ENTRIES {
        return Err(format!("ZIP 数据包条目过多（{total_entries}）"));
    }
    let cd_size = read_u32(bytes, eocd + 12)? as usize;
    let cd_offset = read_u32(bytes, eocd + 16)? as usize;
    if cd_offset.checked_add(cd_size).is_none_or(|end| end > bytes.len()) {
        return Err("ZIP 中央目录超出文件范围".into());
    }
    let mut cursor = cd_offset;
    let mut entries = BTreeMap::new();
    let mut total_uncompressed: usize = 0;
    for _ in 0..total_entries {
        if cursor + 46 > bytes.len() || bytes[cursor..cursor + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err("ZIP 中央目录条目损坏".into());
        }
        let flags = read_u16(bytes, cursor + 8)?;
        if flags & 0x0001 != 0 {
            return Err("不支持加密 ZIP 数据包".into());
        }
        let method = read_u16(bytes, cursor + 10)?;
        let crc = read_u32(bytes, cursor + 16)?;
        let comp_size = read_u32(bytes, cursor + 20)? as usize;
        let uncomp_size = read_u32(bytes, cursor + 24)? as usize;
        let name_len = read_u16(bytes, cursor + 28)? as usize;
        let extra_len = read_u16(bytes, cursor + 30)? as usize;
        let comment_len = read_u16(bytes, cursor + 32)? as usize;
        let local_offset = read_u32(bytes, cursor + 42)? as usize;
        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| "ZIP 条目名称长度无效".to_string())?;
        let name_bytes = bytes
            .get(name_start..name_end)
            .ok_or_else(|| "ZIP 条目名称被截断".to_string())?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| "ZIP 条目名称不是有效 UTF-8".to_string())?
            .to_string();
        validate_entry_name(&name)?;
        cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| "ZIP 中央目录损坏".to_string())?;
        if cursor > bytes.len() {
            return Err("ZIP 中央目录被截断".into());
        }
        if entries.contains_key(&name) {
            return Err(format!("ZIP 数据包包含重复文件 `{name}`"));
        }
        if uncomp_size > MAX_ZIP_ENTRY_BYTES {
            return Err(format!("ZIP 条目 `{name}` 解压后超过大小上限"));
        }
        total_uncompressed = total_uncompressed
            .checked_add(uncomp_size)
            .ok_or_else(|| "ZIP 解压总大小溢出".to_string())?;
        if total_uncompressed > MAX_ZIP_TOTAL_BYTES {
            return Err("ZIP 数据包解压后总大小超过上限".into());
        }
        // Local header.
        if local_offset + 30 > bytes.len()
            || bytes[local_offset..local_offset + 4] != [0x50, 0x4b, 0x03, 0x04]
        {
            return Err(format!("ZIP 条目 `{name}` 的本地文件头损坏"));
        }
        let local_name_len = read_u16(bytes, local_offset + 26)? as usize;
        let local_extra_len = read_u16(bytes, local_offset + 28)? as usize;
        let data_start = local_offset
            .checked_add(30)
            .and_then(|v| v.checked_add(local_name_len))
            .and_then(|v| v.checked_add(local_extra_len))
            .ok_or_else(|| "ZIP 条目偏移溢出".to_string())?;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or_else(|| "ZIP 条目大小溢出".to_string())?;
        let compressed = bytes
            .get(data_start..data_end)
            .ok_or_else(|| format!("ZIP 条目 `{name}` 数据被截断"))?;
        let data = match method {
            0 => {
                if comp_size != uncomp_size {
                    return Err(format!("ZIP 条目 `{name}` 大小不一致"));
                }
                compressed.to_vec()
            }
            8 => {
                let mut decoder = DeflateDecoder::new(Cursor::new(compressed));
                let mut data = Vec::new();
                decoder
                    .by_ref()
                    .take(MAX_ZIP_ENTRY_BYTES as u64 + 1)
                    .read_to_end(&mut data)
                    .map_err(|err| format!("ZIP 条目 `{name}` 解压失败：{err}"))?;
                if data.len() > MAX_ZIP_ENTRY_BYTES {
                    return Err(format!("ZIP 条目 `{name}` 解压后超过大小上限"));
                }
                if data.len() != uncomp_size {
                    return Err(format!("ZIP 条目 `{name}` 解压大小与目录不一致"));
                }
                data
            }
            other => {
                return Err(format!(
                    "ZIP 条目 `{name}` 使用了不支持的压缩方式 {other}"
                ));
            }
        };
        if data.len() != uncomp_size {
            return Err(format!("ZIP 条目 `{name}` 大小与目录不一致"));
        }
        let actual_crc = crc32fast::hash(&data);
        if actual_crc != crc {
            return Err(format!(
                "ZIP 条目 `{name}` CRC32 校验失败（期望 {crc:08x}，实际 {actual_crc:08x}）"
            ));
        }
        entries.insert(name, data);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VariableData;

    fn sample_bundle() -> BundleData {
        BundleData {
            app_version: "0.6.2-test".into(),
            exported_at: 1_700_000_000_123,
            includes_history: true,
            includes_credentials: false,
            globals: vec![VariableData {
                key: "base_url".into(),
                value: "https://api.example.com".into(),
                description: "endpoint".into(),
                secret: false,
                enabled: true,
                initial_value: None,
            }],
            settings: BundleSettings {
                theme: "daylight".into(),
                ..BundleSettings::default()
            },
            history: Vec::new(),
            websocket_saved: vec![WebSocketSavedRequestData {
                id: "ws-1".into(),
                name: "聊天".into(),
                url: "wss://ws.example.com/socket".into(),
                headers_text: "X-Trace: keep".into(),
                subprotocol: "chat".into(),
            }],
            sse_saved: vec![SseSavedRequestData {
                id: "sse-1".into(),
                name: "事件流".into(),
                url: "https://api.example.com/events".into(),
                headers_text: "Accept: text/event-stream".into(),
            }],
            doc_comments: vec![DocCommentData {
                id: "doccmt-1".into(),
                collection_id: "col-1".into(),
                target_kind: "collection".into(),
                target_id: String::new(),
                author: "审阅者".into(),
                content: "请补充错误码".into(),
                created_at_ms: 1_700_000_000_000,
                resolved: false,
            }],
            ..BundleData::default()
        }
    }

    #[test]
    fn zip_bundle_roundtrips_entries_manifest_and_checksums() {
        let mut bundle = sample_bundle();
        bundle.checksum = bundle_checksum(&bundle);
        let zip = bundle_to_zip(&bundle).unwrap();
        assert!(is_zip_bundle(&zip));
        assert!(zip.starts_with(b"PK\x03\x04"));
        let entries = read_zip(&zip).unwrap();
        for required in [
            "manifest.json",
            "globals.json",
            "settings.json",
            "history.json",
            "websocket_saved.json",
            "sse_saved.json",
            "doc_comments.json",
        ] {
            assert!(entries.contains_key(required), "missing {required}");
        }
        let manifest: ZipManifest =
            serde_json::from_slice(entries.get("manifest.json").unwrap()).unwrap();
        assert_eq!(manifest.format, BUNDLE_ZIP_FORMAT);
        assert_eq!(manifest.schema_version, BUNDLE_SCHEMA_VERSION);
        assert_eq!(manifest.app_version, "0.6.2-test");
        assert!(manifest.includes.history);
        assert!(!manifest.includes.credentials);
        assert!(manifest.includes.globals && manifest.includes.settings);
        assert_eq!(manifest.checksums.len(), 6);
        assert!(manifest.checksums.contains_key("globals.json"));

        let parsed = parse_bundle_zip(&zip).unwrap();
        assert_eq!(parsed.globals.len(), 1);
        assert_eq!(parsed.globals[0].key, "base_url");
        assert_eq!(parsed.settings.theme, "daylight");
        assert_eq!(parsed.websocket_saved[0].id, "ws-1");
        assert_eq!(parsed.websocket_saved[0].subprotocol, "chat");
        assert_eq!(parsed.sse_saved[0].id, "sse-1");
        assert_eq!(parsed.doc_comments[0].id, "doccmt-1");
        assert_eq!(parsed.doc_comments[0].content, "请补充错误码");
        assert!(parsed.includes_history);
        assert_eq!(parsed.app_version, "0.6.2-test");
        assert_eq!(parsed.exported_at, 1_700_000_000_123);
        assert!(parsed.checksum.len() == 64);
    }

    #[test]
    fn zip_bundle_rejects_tampering_missing_manifest_and_unsafe_paths() {
        let bundle = sample_bundle();
        let zip = bundle_to_zip(&bundle).unwrap();
        // Tamper globals.json while leaving the manifest checksum stale.
        let entries = read_zip(&zip).unwrap();
        let mut files: Vec<(String, Vec<u8>)> = entries.into_iter().collect();
        files.sort();
        let globals = files
            .iter_mut()
            .find(|(name, _)| name == "globals.json")
            .unwrap();
        globals.1.extend_from_slice(b" ");
        let tampered = write_zip(&files).unwrap();
        let err = parse_bundle_zip(&tampered).unwrap_err();
        assert!(err.contains("globals.json") && err.contains("校验和不匹配"), "{err}");

        // Missing manifest.json.
        let no_manifest = write_zip(&[("globals.json".into(), b"[]".to_vec())]).unwrap();
        let err = parse_bundle_zip(&no_manifest).unwrap_err();
        assert!(err.contains("manifest.json"), "{err}");

        // Non-ZIP input.
        assert!(parse_bundle_zip(b"not a zip").is_err());

        // Unsafe / duplicate entry names are rejected by the ZIP reader.
        let unsafe_zip =
            write_zip(&[("../evil.json".into(), b"x".to_vec())]).unwrap();
        let err = read_zip(&unsafe_zip).unwrap_err();
        assert!(err.contains("路径不安全"), "{err}");
        let duplicate = write_zip(&[
            ("a.json".into(), b"1".to_vec()),
            ("a.json".into(), b"2".to_vec()),
        ])
        .unwrap();
        let err = read_zip(&duplicate).unwrap_err();
        assert!(err.contains("重复文件"), "{err}");
    }
}
