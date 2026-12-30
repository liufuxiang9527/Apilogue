//! Passphrase encryption for `.apilogue` configuration bundles.
//!
//! Envelope format (JSON):
//! `{ format: "apilogue-bundle-encrypted", version: 1, encrypted: true,
//!    kdf: "pbkdf2-hmac-sha256", iterations: 100000, salt, nonce, ciphertext }`
//! Key derivation: PBKDF2-HMAC-SHA256 (100 000 iterations, 16-byte random salt).
//! Cipher: AES-256-GCM (12-byte random nonce, ciphertext with 16-byte tag).
//! The inner plaintext is the normal `.apilogue` JSON (schema v2 + SHA-256
//! checksum), so [`crate::parse_bundle_json`] still validates it after decrypt.

use base64::Engine as _;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::pbkdf2;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use std::num::NonZeroU32;

pub const BUNDLE_ENCRYPTION_FORMAT: &str = "apilogue-bundle-encrypted";
pub const BUNDLE_ENCRYPTION_VERSION: u32 = 1;
pub const BUNDLE_ENCRYPTION_KDF: &str = "pbkdf2-hmac-sha256";
pub const BUNDLE_ENCRYPTION_ITERATIONS: u32 = 100_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const AAD: &[u8] = b"apilogue-bundle-encrypted-v1";

/// True when the text is an encrypted `.apilogue` envelope (or a bundle JSON
/// marked `"encrypted": true`).
pub fn is_encrypted_bundle_json(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(obj) = value.as_object() else {
        return false;
    };
    let format = obj.get("format").and_then(Value::as_str).unwrap_or("");
    format == BUNDLE_ENCRYPTION_FORMAT
        || (format.starts_with("apilogue-bundle")
            && obj.get("encrypted").and_then(Value::as_bool) == Some(true))
}

/// Encrypt a plain `.apilogue` JSON string with a passphrase.
pub fn encrypt_bundle_json(plain_json: &str, password: &str) -> Result<String, String> {
    if password.trim().is_empty() {
        return Err("加密数据包需要输入密码".to_string());
    }
    let rng = SystemRandom::new();
    let mut salt = [0u8; SALT_LEN];
    rng.fill(&mut salt)
        .map_err(|_| "无法生成加密随机盐".to_string())?;
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rng.fill(&mut nonce_bytes)
        .map_err(|_| "无法生成加密随机 nonce".to_string())?;
    let mut key = [0u8; KEY_LEN];
    let iterations = NonZeroU32::new(BUNDLE_ENCRYPTION_ITERATIONS)
        .ok_or_else(|| "无效的加密迭代次数".to_string())?;
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        &salt,
        password.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, &key)
        .map_err(|_| "无法初始化 AES-256-GCM".to_string())?;
    let key_handle = LessSafeKey::new(unbound);
    let mut in_out = plain_json.as_bytes().to_vec();
    key_handle
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(AAD),
            &mut in_out,
        )
        .map_err(|_| "加密数据包失败".to_string())?;
    let b64 = base64::engine::general_purpose::STANDARD;
    let envelope = json!({
        "format": BUNDLE_ENCRYPTION_FORMAT,
        "version": BUNDLE_ENCRYPTION_VERSION,
        "encrypted": true,
        "kdf": BUNDLE_ENCRYPTION_KDF,
        "iterations": BUNDLE_ENCRYPTION_ITERATIONS,
        "salt": b64.encode(salt),
        "nonce": b64.encode(nonce_bytes),
        "ciphertext": b64.encode(&in_out),
    });
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&envelope).unwrap_or_default()
    ))
}

/// Decrypt an encrypted `.apilogue` envelope back to its plain JSON text.
/// Returns readable Chinese errors for wrong passwords / malformed envelopes.
pub fn decrypt_bundle_json(envelope_json: &str, password: &str) -> Result<String, String> {
    if password.trim().is_empty() {
        return Err("请输入数据包解密密码".to_string());
    }
    let value: Value = serde_json::from_str(envelope_json)
        .map_err(|e| format!("加密数据包不是有效 JSON：{e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "加密数据包格式无效：应为 JSON 对象".to_string())?;
    let format = obj.get("format").and_then(Value::as_str).unwrap_or("");
    let encrypted = obj.get("encrypted").and_then(Value::as_bool) == Some(true);
    if format != BUNDLE_ENCRYPTION_FORMAT
        && !(format.starts_with("apilogue-bundle") && encrypted)
    {
        return Err("不是已加密的配置数据包".to_string());
    }
    let version = obj.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version > BUNDLE_ENCRYPTION_VERSION as u64 {
        return Err(format!(
            "加密数据包版本 v{version} 高于当前支持版本 v{BUNDLE_ENCRYPTION_VERSION}，请升级 Apilogue"
        ));
    }
    if version != BUNDLE_ENCRYPTION_VERSION as u64 {
        return Err("加密数据包版本无效".to_string());
    }
    let kdf = obj
        .get("kdf")
        .and_then(Value::as_str)
        .unwrap_or(BUNDLE_ENCRYPTION_KDF);
    if kdf != BUNDLE_ENCRYPTION_KDF {
        return Err(format!(
            "不支持的密钥派生算法 `{kdf}`（仅支持 {BUNDLE_ENCRYPTION_KDF}）"
        ));
    }
    let iterations = obj
        .get("iterations")
        .and_then(Value::as_u64)
        .unwrap_or(BUNDLE_ENCRYPTION_ITERATIONS as u64);
    if !(1..=2_000_000).contains(&iterations) {
        return Err("加密数据包迭代次数超出允许范围".to_string());
    }
    let b64 = base64::engine::general_purpose::STANDARD;
    let decode = |key: &str| -> Result<Vec<u8>, String> {
        let raw = obj
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("加密数据包缺少 `{key}` 字段"))?;
        b64.decode(raw)
            .map_err(|_| format!("加密数据包格式无效：`{key}` Base64 解码失败"))
    };
    let salt = decode("salt")?;
    let nonce_vec = decode("nonce")?;
    let mut data = decode("ciphertext")?;
    if salt.len() != SALT_LEN || nonce_vec.len() != NONCE_LEN || data.is_empty() {
        return Err("加密数据包格式无效：盐 / nonce / 密文长度不正确".to_string());
    }
    let mut nonce_bytes = [0u8; NONCE_LEN];
    nonce_bytes.copy_from_slice(&nonce_vec);
    let mut key = [0u8; KEY_LEN];
    let iterations = NonZeroU32::new(iterations as u32)
        .ok_or_else(|| "无效的加密迭代次数".to_string())?;
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        &salt,
        password.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&AES_256_GCM, &key)
        .map_err(|_| "无法初始化 AES-256-GCM".to_string())?;
    let key_handle = LessSafeKey::new(unbound);
    let plain = key_handle
        .open_in_place(
            Nonce::assume_unique_for_key(nonce_bytes),
            Aad::from(AAD),
            &mut data,
        )
        .map_err(|_| "数据包密码错误，或文件已损坏（无法解密）".to_string())?
        .to_vec();
    String::from_utf8(plain)
        .map_err(|_| "解密后的数据包不是合法 UTF-8 文本".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypted_bundle_roundtrips_and_rejects_bad_password_or_tampering() {
        let plain = "{\"format\":\"apilogue-bundle\",\"version\":1,\"collections\":[]}";
        assert!(!is_encrypted_bundle_json(plain));
        assert!(encrypt_bundle_json(plain, "   ").is_err());
        let envelope = encrypt_bundle_json(plain, "correct horse").unwrap();
        assert!(is_encrypted_bundle_json(&envelope));
        let parsed: Value = serde_json::from_str(&envelope).unwrap();
        assert_eq!(parsed["format"], BUNDLE_ENCRYPTION_FORMAT);
        assert_eq!(parsed["encrypted"], true);
        assert_eq!(parsed["kdf"], BUNDLE_ENCRYPTION_KDF);
        assert_eq!(parsed["iterations"], BUNDLE_ENCRYPTION_ITERATIONS);
        assert!(!envelope.contains("apilogue-bundle\",\"version"));
        let decrypted = decrypt_bundle_json(&envelope, "correct horse").unwrap();
        assert_eq!(decrypted, plain);
        // Different salt/nonce produce different ciphertext for the same input.
        let envelope2 = encrypt_bundle_json(plain, "correct horse").unwrap();
        assert_ne!(envelope, envelope2);

        assert!(decrypt_bundle_json(&envelope, "wrong password")
            .unwrap_err()
            .contains("密码错误"));
        assert!(decrypt_bundle_json(&envelope, "").unwrap_err().contains("密码"));
        assert!(decrypt_bundle_json(plain, "correct horse")
            .unwrap_err()
            .contains("不是已加密"));

        // Tamper with the ciphertext.
        let mut tampered = parsed.clone();
        let mut cipher = base64::engine::general_purpose::STANDARD
            .decode(tampered["ciphertext"].as_str().unwrap())
            .unwrap();
        cipher[0] ^= 0x5a;
        tampered["ciphertext"] = json!(base64::engine::general_purpose::STANDARD.encode(cipher));
        assert!(decrypt_bundle_json(&tampered.to_string(), "correct horse")
            .unwrap_err()
            .contains("无法解密"));

        // Future envelope version is rejected with an upgrade hint.
        let mut future = parsed.clone();
        future["version"] = json!(99);
        let err = decrypt_bundle_json(&future.to_string(), "correct horse").unwrap_err();
        assert!(err.contains("高于当前支持版本"), "{err}");
        // Missing fields / bad base64.
        let mut missing = parsed.clone();
        missing.as_object_mut().unwrap().remove("salt");
        assert!(decrypt_bundle_json(&missing.to_string(), "correct horse")
            .unwrap_err()
            .contains("salt"));
    }
}
