//! UPD-16 delta update packages.
//!
//! A delta package is a simple signed binary patch from a base executable to
//! the full installer. The manifest carries an optional `delta` block with its
//! own SHA-256 + Ed25519 signature and optional `base_sha256`; after applying
//! the patch the resulting full package is re-verified against the regular
//! manifest `sha256` + `signature`.
//!
//! Binary format (little-endian):
//! - magic `APDLT001` (8 bytes)
//! - target length `u64`
//! - sequence of operations:
//!   - `0x00` END
//!   - `0x01` COPY: base offset `u64`, length `u64`
//!   - `0x02` INSERT: length `u64`, raw bytes

use crate::{part_path, UpdateError};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const DELTA_MAGIC: &[u8; 8] = b"APDLT001";
/// Safety cap for the reconstructed package size.
pub const DELTA_MAX_OUTPUT_BYTES: u64 = 512 * 1024 * 1024;
const BLOCK_LEN: usize = 32;
const BLOCK_STRIDE: usize = 16;

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn push_copy(out: &mut Vec<u8>, offset: u64, len: u64) {
    out.push(1);
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&len.to_le_bytes());
}

fn push_insert(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(2);
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// UPD-16: build a deterministic binary patch from `base` to `target`.
pub fn create_delta_patch(base: &[u8], target: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(target.len() / 2 + 64);
    out.extend_from_slice(DELTA_MAGIC);
    out.extend_from_slice(&(target.len() as u64).to_le_bytes());
    if base.len() < BLOCK_LEN
        || target.len() < BLOCK_LEN
        || target.len() > DELTA_MAX_OUTPUT_BYTES as usize
    {
        if !target.is_empty() {
            push_insert(&mut out, target);
        }
        out.push(0);
        return out;
    }
    let mut index: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut pos = 0usize;
    while pos + BLOCK_LEN <= base.len() {
        let key = fnv1a(&base[pos..pos + BLOCK_LEN]);
        index.entry(key).or_default().push(pos);
        pos += BLOCK_STRIDE;
    }
    let mut literal_start = 0usize;
    let mut cur = 0usize;
    while cur < target.len() {
        if cur + BLOCK_LEN <= target.len() {
            let key = fnv1a(&target[cur..cur + BLOCK_LEN]);
            if let Some(candidates) = index.get(&key) {
                let mut matched = None;
                for &offset in candidates {
                    if base.len() - offset >= BLOCK_LEN
                        && &base[offset..offset + BLOCK_LEN] == &target[cur..cur + BLOCK_LEN]
                    {
                        let mut len = BLOCK_LEN;
                        while offset + len < base.len()
                            && cur + len < target.len()
                            && base[offset + len] == target[cur + len]
                        {
                            len += 1;
                        }
                        matched = Some((offset, len));
                        break;
                    }
                }
                if let Some((offset, len)) = matched {
                    if literal_start < cur {
                        push_insert(&mut out, &target[literal_start..cur]);
                    }
                    push_copy(&mut out, offset as u64, len as u64);
                    cur += len;
                    literal_start = cur;
                    continue;
                }
            }
        }
        cur += 1;
    }
    if literal_start < target.len() {
        push_insert(&mut out, &target[literal_start..]);
    }
    out.push(0);
    out
}

fn delta_invalid(message: impl Into<String>) -> UpdateError {
    UpdateError::DeltaInvalid(message.into())
}

fn read_u64(data: &[u8], cursor: &mut usize) -> Result<u64, UpdateError> {
    if *cursor + 8 > data.len() {
        return Err(delta_invalid("差分更新包被截断（缺少 64 位字段）"));
    }
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&data[*cursor..*cursor + 8]);
    *cursor += 8;
    Ok(u64::from_le_bytes(buf))
}

/// UPD-16: apply a delta package to `base_path` and write the reconstructed
/// package to `dest_path`, returning its size and SHA-256.
pub fn apply_delta_file(
    base_path: &Path,
    delta_path: &Path,
    dest_path: &Path,
) -> Result<crate::DownloadedUpdate, UpdateError> {
    let delta = fs::read(delta_path).map_err(|err| {
        UpdateError::Io(format!("读取差分更新包 {} 失败：{err}", delta_path.display()))
    })?;
    if delta.len() < DELTA_MAGIC.len() + 8 || &delta[..DELTA_MAGIC.len()] != DELTA_MAGIC {
        return Err(delta_invalid("差分更新包格式无效（magic 不匹配）"));
    }
    let mut cursor = DELTA_MAGIC.len();
    let target_len = read_u64(&delta, &mut cursor)?;
    if target_len > DELTA_MAX_OUTPUT_BYTES {
        return Err(delta_invalid(format!(
            "差分更新包目标大小 {} 字节超过上限 {} 字节",
            target_len, DELTA_MAX_OUTPUT_BYTES
        )));
    }
    let base_len = fs::metadata(base_path)
        .map_err(|err| {
            UpdateError::Io(format!("读取基线文件 {} 失败：{err}", base_path.display()))
        })?
        .len();
    let mut base = File::open(base_path).map_err(|err| {
        UpdateError::Io(format!("打开基线文件 {} 失败：{err}", base_path.display()))
    })?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            UpdateError::Io(format!("无法创建输出目录 {}：{err}", parent.display()))
        })?;
    }
    let part = part_path(dest_path);
    let mut out_file = File::create(&part)
        .map_err(|err| UpdateError::Io(format!("无法创建临时文件 {}：{err}", part.display())))?;
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    let cleanup = |path: &Path| {
        let _ = fs::remove_file(path);
    };
    let result: Result<(), UpdateError> = (|| {
        loop {
            if cursor >= delta.len() {
                return Err(delta_invalid("差分更新包缺少结束标记"));
            }
            let tag = delta[cursor];
            cursor += 1;
            match tag {
                0 => break,
                1 => {
                    let offset = read_u64(&delta, &mut cursor)?;
                    let len = read_u64(&delta, &mut cursor)?;
                    if offset.checked_add(len).is_none_or(|end| end > base_len) {
                        return Err(delta_invalid("差分 COPY 范围超出基线文件大小"));
                    }
                    if written.checked_add(len).is_none_or(|total| total > target_len) {
                        return Err(delta_invalid("差分 COPY 输出超过目标大小"));
                    }
                    base.seek(SeekFrom::Start(offset)).map_err(|err| {
                        UpdateError::Io(format!("定位基线文件失败：{err}"))
                    })?;
                    let mut remaining = len;
                    while remaining > 0 {
                        let want = remaining.min(buf.len() as u64) as usize;
                        let read = base.read(&mut buf[..want]).map_err(|err| {
                            UpdateError::Io(format!("读取基线文件失败：{err}"))
                        })?;
                        if read == 0 {
                            return Err(delta_invalid("差分 COPY 读取基线文件提前结束"));
                        }
                        out_file.write_all(&buf[..read]).map_err(|err| {
                            UpdateError::Io(format!("写入重建更新包失败：{err}"))
                        })?;
                        hasher.update(&buf[..read]);
                        remaining -= read as u64;
                        written += read as u64;
                    }
                }
                2 => {
                    let len = read_u64(&delta, &mut cursor)?;
                    let end = cursor
                        .checked_add(len as usize)
                        .filter(|end| *end <= delta.len())
                        .ok_or_else(|| delta_invalid("差分 INSERT 数据被截断"))?;
                    if written.checked_add(len).is_none_or(|total| total > target_len) {
                        return Err(delta_invalid("差分 INSERT 输出超过目标大小"));
                    }
                    let bytes = &delta[cursor..end];
                    out_file
                        .write_all(bytes)
                        .map_err(|err| UpdateError::Io(format!("写入重建更新包失败：{err}")))?;
                    hasher.update(bytes);
                    cursor = end;
                    written += len;
                }
                other => {
                    return Err(delta_invalid(format!(
                        "差分更新包包含未知操作码 0x{other:02x}"
                    )));
                }
            }
        }
        if cursor != delta.len() {
            return Err(delta_invalid("差分更新包结束标记后存在多余数据"));
        }
        if written != target_len {
            return Err(delta_invalid(format!(
                "差分更新包输出大小不匹配（期望 {}，实际 {}）",
                target_len, written
            )));
        }
        out_file
            .flush()
            .map_err(|err| UpdateError::Io(format!("刷新重建更新包失败：{err}")))?;
        Ok(())
    })();
    drop(out_file);
    if let Err(err) = result {
        cleanup(&part);
        return Err(err);
    }
    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&part, dest_path).map_err(|err| {
        cleanup(&part);
        UpdateError::Io(format!(
            "无法保存重建更新包到 {}：{err}",
            dest_path.display()
        ))
    })?;
    let sha = hex::encode(hasher.finalize());
    Ok(crate::DownloadedUpdate {
        path: dest_path.to_path_buf(),
        bytes: written,
        sha256: sha,
    })
}

/// UPD-16: compute SHA-256 of a file on disk (used for delta base validation).
pub fn file_sha256(path: &Path) -> Result<String, UpdateError> {
    let mut file = File::open(path)
        .map_err(|err| UpdateError::Io(format!("读取 {} 失败：{err}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| UpdateError::Io(format!("读取 {} 失败：{err}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "apilogue-delta-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn delta_patch_roundtrips_and_rejects_malformed_patches() {
        let mut base = Vec::new();
        for i in 0..400u32 {
            base.extend_from_slice(format!("line-{i:04}-The quick brown fox jumps over the lazy dog\n").as_bytes());
        }
        let mut target = base.clone();
        // Insert, modify and remove sections to exercise COPY + INSERT.
        target.splice(200..200, b"INSERTED-PAYLOAD-0123456789".iter().copied());
        target[500..520].fill(b'X');
        let patch = create_delta_patch(&base, &target);
        assert!(patch.starts_with(DELTA_MAGIC));
        assert!(patch.len() < target.len(), "patch {} target {}", patch.len(), target.len());
        let dir = temp_dir("roundtrip");
        let base_path = dir.join("base.bin");
        let delta_path = dir.join("delta.patch");
        let out_path = dir.join("out.bin");
        fs::write(&base_path, &base).unwrap();
        fs::write(&delta_path, &patch).unwrap();
        let result = apply_delta_file(&base_path, &delta_path, &out_path).unwrap();
        assert_eq!(fs::read(&out_path).unwrap(), target);
        assert_eq!(result.bytes, target.len() as u64);
        assert_eq!(result.sha256, crate::sha256_hex(&target));

        // Literal-only patch for tiny / unrelated targets.
        let small_target = b"tiny-target";
        let literal_patch = create_delta_patch(&base, small_target);
        fs::write(&delta_path, &literal_patch).unwrap();
        let out2 = apply_delta_file(&base_path, &delta_path, &dir.join("out2.bin")).unwrap();
        assert_eq!(out2.bytes, small_target.len() as u64);
        assert_eq!(fs::read(&dir.join("out2.bin")).unwrap(), small_target);

        // Bad magic, truncated op and out-of-range copy are rejected.
        fs::write(&delta_path, b"BADMAGIC").unwrap();
        assert!(matches!(
            apply_delta_file(&base_path, &delta_path, &dir.join("bad.bin")).unwrap_err(),
            UpdateError::DeltaInvalid(_)
        ));
        let mut truncated = Vec::new();
        truncated.extend_from_slice(DELTA_MAGIC);
        truncated.extend_from_slice(&8u64.to_le_bytes());
        truncated.push(1);
        truncated.extend_from_slice(&0u64.to_le_bytes());
        fs::write(&delta_path, truncated).unwrap();
        assert!(matches!(
            apply_delta_file(&base_path, &delta_path, &dir.join("bad.bin")).unwrap_err(),
            UpdateError::DeltaInvalid(_)
        ));
        let mut oob = Vec::new();
        oob.extend_from_slice(DELTA_MAGIC);
        oob.extend_from_slice(&8u64.to_le_bytes());
        push_copy(&mut oob, 999_999, 8);
        oob.push(0);
        fs::write(&delta_path, oob).unwrap();
        assert!(matches!(
            apply_delta_file(&base_path, &delta_path, &dir.join("bad.bin")).unwrap_err(),
            UpdateError::DeltaInvalid(_)
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn delta_manifest_selection_prefers_matching_smaller_delta() {
        let sha = crate::sha256_hex(b"full-installer");
        let mut manifest = crate::ReleaseManifest {
            schema: 1,
            channel: Some("stable".into()),
            version: "0.7.0".into(),
            release_date: "2027-01-01".into(),
            security: false,
            notes: String::new(),
            notes_en: String::new(),
            url: "https://example.com/Apilogue-0.7.0.exe".into(),
            size: 1000,
            sha256: sha.clone(),
            signature: "sig".into(),
            rollout: None,
            delta: Some(crate::DeltaInfo {
                from_version: "0.6.2".into(),
                url: "https://example.com/Apilogue-0.6.2-to-0.7.0.patch".into(),
                size: 120,
                sha256: crate::sha256_hex(b"delta-bytes"),
                signature: "delta-sig".into(),
                base_sha256: crate::sha256_hex(b"old-app"),
            }),
        };
        let base_sha = crate::sha256_hex(b"old-app");
        let choice = crate::choose_update_package(
            &manifest,
            "0.6.2",
            "https://example.com/latest.json",
            "",
            Some(&base_sha),
        )
        .unwrap();
        assert!(matches!(choice, crate::UpdatePackageChoice::Delta { .. }));
        assert_eq!(choice.size(), 120);
        // Base hash mismatch / wrong version / delta not smaller => full package.
        let wrong_base = crate::sha256_hex(b"other-app");
        assert!(matches!(
            crate::choose_update_package(
                &manifest,
                "0.6.2",
                "https://example.com/latest.json",
                "",
                Some(&wrong_base)
            )
            .unwrap(),
            crate::UpdatePackageChoice::Full { .. }
        ));
        assert!(matches!(
            crate::choose_update_package(
                &manifest,
                "0.6.1",
                "https://example.com/latest.json",
                "",
                Some(&base_sha)
            )
            .unwrap(),
            crate::UpdatePackageChoice::Full { .. }
        ));
        manifest.delta.as_mut().unwrap().size = 2000;
        assert!(matches!(
            crate::choose_update_package(
                &manifest,
                "0.6.2",
                "https://example.com/latest.json",
                "",
                Some(&base_sha)
            )
            .unwrap(),
            crate::UpdatePackageChoice::Full { .. }
        ));
        // Mirror replacement applies to delta URL as well.
        manifest.delta.as_mut().unwrap().size = 120;
        let choice = crate::choose_update_package(
            &manifest,
            "0.6.2",
            "https://example.com/latest.json",
            "https://mirror.example/apilogue/",
            Some(&base_sha),
        )
        .unwrap();
        match choice {
            crate::UpdatePackageChoice::Delta { url, .. } => {
                assert_eq!(
                    url,
                    "https://mirror.example/apilogue/Apilogue-0.6.2-to-0.7.0.patch"
                );
            }
            _ => panic!("expected delta"),
        }
        // Manifest JSON parsing validates the delta block.
        let json = serde_json::to_string(&manifest).unwrap();
        let parsed = crate::parse_manifest(&json).unwrap();
        assert_eq!(parsed.delta.unwrap().size, 120);
        manifest.delta.as_mut().unwrap().sha256 = "bad".into();
        let bad_json = serde_json::to_string(&manifest).unwrap();
        assert!(matches!(
            crate::parse_manifest(&bad_json).unwrap_err(),
            UpdateError::InvalidManifest(_)
        ));
        let _ = Cell::new(sha);
    }
}
