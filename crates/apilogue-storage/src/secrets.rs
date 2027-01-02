//! At-rest credential protection (SEC-01 / DAV-03).
//!
//! Sensitive literal values in `state.json` (WebDAV password, auth
//! token/password/API key in workspace / collections / requests / history
//! snapshots, and `secret: true` variables) are encrypted before writing and
//! decrypted on load. Encrypted values are stored as `enc:v1:<base64>`.
//!
//! - Windows: per-user DPAPI (`CryptProtectData` / `CryptUnprotectData`), no
//!   key file is needed and the blobs are bound to the current Windows account.
//! - Other platforms: AES-256-GCM (ring) with a random 256-bit key stored in
//!   `credentials.key` next to `state.json` (best-effort file permissions).
//!
//! Empty values and `{{variable}}` templates are left untouched; plaintext
//! values from older state files load normally and become encrypted on the
//! next save.

use crate::AppStateData;
use base64::Engine as _;
use std::path::Path;

/// Marker prefix for protected values written to `state.json`.
pub(crate) const ENC_PREFIX: &str = "enc:v1:";

fn b64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(text.as_bytes())
        .map_err(|e| format!("密文 Base64 无效：{e}"))
}

/// Whether `value` is already an encrypted marker.
pub(crate) fn is_encrypted(value: &str) -> bool {
    value.starts_with(ENC_PREFIX)
}

fn is_template_reference(value: &str) -> bool {
    value.contains("{{") && value.contains("}}")
}

#[cfg(windows)]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    const ENTROPY: &[u8] = b"Apilogue.Credentials.v1";

    /// Windows DPAPI needs no external key material.
    pub struct Vault;

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr() as *mut u8,
        }
    }

    impl Vault {
        pub fn load_or_create(_dir: &std::path::Path) -> Result<Self, String> {
            Ok(Vault)
        }

        pub fn seal(&self, plaintext: &str) -> Result<Vec<u8>, String> {
            let input = plaintext.as_bytes();
            let entropy = ENTROPY;
            let in_blob = blob(input);
            let entropy_blob = blob(entropy);
            let mut out = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = unsafe {
                CryptProtectData(
                    &in_blob,
                    ptr::null(),
                    &entropy_blob,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "DPAPI 加密失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            let bytes = unsafe {
                std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()
            };
            unsafe {
                LocalFree(out.pbData as _);
            }
            Ok(bytes)
        }

        pub fn open(&self, data: &[u8]) -> Result<String, String> {
            let entropy = ENTROPY;
            let in_blob = blob(data);
            let entropy_blob = blob(entropy);
            let mut out = CRYPT_INTEGER_BLOB {
                cbData: 0,
                pbData: ptr::null_mut(),
            };
            let ok = unsafe {
                CryptUnprotectData(
                    &in_blob,
                    ptr::null_mut(),
                    &entropy_blob,
                    ptr::null(),
                    ptr::null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut out,
                )
            };
            if ok == 0 {
                return Err(format!(
                    "DPAPI 解密失败：{}",
                    std::io::Error::last_os_error()
                ));
            }
            let bytes = unsafe {
                std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()
            };
            unsafe {
                LocalFree(out.pbData as _);
            }
            String::from_utf8(bytes).map_err(|e| format!("解密后的凭据不是合法 UTF-8：{e}"))
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    use ring::rand::{SecureRandom, SystemRandom};
    use std::fs;
    use std::path::Path;

    const KEY_FILE: &str = "credentials.key";

    pub struct Vault {
        key: [u8; 32],
    }

    impl Vault {
        pub fn load_or_create(dir: &Path) -> Result<Self, String> {
            let path = dir.join(KEY_FILE);
            if let Ok(bytes) = fs::read(&path) {
                if bytes.len() == 32 {
                    let mut key = [0u8; 32];
                    key.copy_from_slice(&bytes);
                    return Ok(Self { key });
                }
            }
            let rng = SystemRandom::new();
            let mut key = [0u8; 32];
            rng.fill(&mut key)
                .map_err(|_| "无法生成凭据加密密钥".to_string())?;
            fs::create_dir_all(dir).map_err(|e| format!("无法创建数据目录：{e}"))?;
            fs::write(&path, key).map_err(|e| format!("无法写入凭据密钥：{e}"))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
            Ok(Self { key })
        }

        fn key(&self) -> Result<LessSafeKey, String> {
            let unbound =
                UnboundKey::new(&AES_256_GCM, &self.key).map_err(|_| "AES 密钥无效".to_string())?;
            Ok(LessSafeKey::new(unbound))
        }

        pub fn seal(&self, plaintext: &str) -> Result<Vec<u8>, String> {
            let rng = SystemRandom::new();
            let mut nonce_bytes = [0u8; 12];
            rng.fill(&mut nonce_bytes)
                .map_err(|_| "无法生成随机 nonce".to_string())?;
            let mut out = plaintext.as_bytes().to_vec();
            self.key()?
                .seal_in_place_append_tag(
                    Nonce::assume_unique_for_key(nonce_bytes),
                    Aad::empty(),
                    &mut out,
                )
                .map_err(|_| "AES-GCM 加密失败".to_string())?;
            let mut blob = nonce_bytes.to_vec();
            blob.extend_from_slice(&out);
            Ok(blob)
        }

        pub fn open(&self, data: &[u8]) -> Result<String, String> {
            const TAG_LEN: usize = 16;
            if data.len() < 12 + TAG_LEN {
                return Err("密文长度无效".to_string());
            }
            let mut nonce = [0u8; 12];
            nonce.copy_from_slice(&data[..12]);
            let mut body = data[12..].to_vec();
            let plain = self
                .key()?
                .open_in_place(
                    Nonce::assume_unique_for_key(nonce),
                    Aad::empty(),
                    &mut body,
                )
                .map_err(|_| "AES-GCM 解密失败（密钥不匹配或数据损坏）".to_string())?;
            String::from_utf8(plain.to_vec()).map_err(|e| format!("解密后的凭据不是合法 UTF-8：{e}"))
        }
    }
}

fn protect_value(value: &mut String, vault: &platform::Vault) -> Result<(), String> {
    let current = value.as_str();
    if current.is_empty() || is_encrypted(current) || is_template_reference(current) {
        return Ok(());
    }
    let sealed = vault.seal(current)?;
    *value = format!("{ENC_PREFIX}{}", b64_encode(&sealed));
    Ok(())
}

fn unprotect_value(value: &mut String, vault: &platform::Vault) {
    if let Some(rest) = value.strip_prefix(ENC_PREFIX) {
        match b64_decode(rest).and_then(|blob| vault.open(&blob)) {
            Ok(plain) => *value = plain,
            Err(err) => {
                // Keep the marker rather than clobbering data we cannot decrypt
                // (e.g. a state file copied from another Windows account).
                eprintln!("apilogue: 无法解密已存储的凭据（保留原值）：{err}");
            }
        }
    }
}

fn protect_auth(auth: &mut crate::AuthData, vault: &platform::Vault) -> Result<(), String> {
    for field in [
        &mut auth.token,
        &mut auth.password,
        &mut auth.api_key_value,
        &mut auth.oauth_client_secret,
        &mut auth.oauth_access_token,
        &mut auth.oauth_refresh_token,
        &mut auth.aws_secret_access_key,
        &mut auth.aws_session_token,
        &mut auth.oauth1_consumer_secret,
        &mut auth.oauth1_token,
        &mut auth.oauth1_token_secret,
        &mut auth.hawk_key,
    ] {
        protect_value(field, vault)?;
    }
    Ok(())
}

fn unprotect_auth(auth: &mut crate::AuthData, vault: &platform::Vault) {
    for field in [
        &mut auth.token,
        &mut auth.password,
        &mut auth.api_key_value,
        &mut auth.oauth_client_secret,
        &mut auth.oauth_access_token,
        &mut auth.oauth_refresh_token,
        &mut auth.aws_secret_access_key,
        &mut auth.aws_session_token,
        &mut auth.oauth1_consumer_secret,
        &mut auth.oauth1_token,
        &mut auth.oauth1_token_secret,
        &mut auth.hawk_key,
    ] {
        unprotect_value(field, vault);
    }
}

fn protect_collection(
    collection: &mut crate::CollectionData,
    vault: &platform::Vault,
) -> Result<(), String> {
    protect_auth(&mut collection.auth, vault)?;
    for folder in &mut collection.folders {
        protect_auth(&mut folder.auth, vault)?;
    }
    for var in &mut collection.variables {
        if var.secret {
            protect_value(&mut var.value, vault)?;
            if let Some(initial) = &mut var.initial_value {
                protect_value(initial, vault)?;
            }
        }
    }
    for request in &mut collection.requests {
        protect_auth(&mut request.auth, vault)?;
    }
    Ok(())
}

fn unprotect_collection(collection: &mut crate::CollectionData, vault: &platform::Vault) {
    unprotect_auth(&mut collection.auth, vault);
    for folder in &mut collection.folders {
        unprotect_auth(&mut folder.auth, vault);
    }
    for var in &mut collection.variables {
        if var.secret {
            unprotect_value(&mut var.value, vault);
            if let Some(initial) = &mut var.initial_value {
                unprotect_value(initial, vault);
            }
        }
    }
    for request in &mut collection.requests {
        unprotect_auth(&mut request.auth, vault);
    }
}

/// Encrypt the auth block of an unsaved request draft (COL-08).
pub(crate) fn protect_request_auth(auth: &mut crate::AuthData, dir: &Path) -> Result<(), String> {
    let vault = platform::Vault::load_or_create(dir)?;
    protect_auth(auth, &vault)
}

/// Decrypt the auth block of an unsaved request draft (COL-08).
pub(crate) fn unprotect_request_auth(auth: &mut crate::AuthData, dir: &Path) {
    match platform::Vault::load_or_create(dir) {
        Ok(vault) => unprotect_auth(auth, &vault),
        Err(err) => eprintln!("apilogue: 无法初始化凭据解密：{err}"),
    }
}

/// Encrypt all literal credentials in `state` before writing it to disk.
pub(crate) fn protect_state(state: &mut AppStateData, dir: &Path) -> Result<(), String> {
    let vault = platform::Vault::load_or_create(dir)?;
    protect_auth(&mut state.auth, &vault)?;
    protect_value(&mut state.webdav.password, &vault)?;
    protect_value(&mut state.webdav.e2e_password, &vault)?;
    protect_value(&mut state.network.proxy_password, &vault)?;
    protect_value(&mut state.network.client_cert_password, &vault)?;
    protect_value(&mut state.mock.identity_password, &vault)?;
    protect_value(&mut state.messaging.mqtt.password, &vault)?;
    for env in &mut state.environments {
        for var in &mut env.variables {
            if var.secret {
                protect_value(&mut var.value, &vault)?;
                if let Some(initial) = &mut var.initial_value {
                    protect_value(initial, &vault)?;
                }
            }
        }
    }
    for var in &mut state.globals {
        if var.secret {
            protect_value(&mut var.value, &vault)?;
            if let Some(initial) = &mut var.initial_value {
                protect_value(initial, &vault)?;
            }
        }
    }
    for collection in &mut state.collections {
        protect_collection(collection, &vault)?;
    }
    for entry in &mut state.history {
        if let Some(request) = &mut entry.request {
            protect_auth(&mut request.auth, &vault)?;
        }
    }
    // COL-12: recycle-bin snapshots must not persist literal credentials.
    for item in &mut state.trash {
        if let Some(collection) = &mut item.collection {
            protect_collection(collection, &vault)?;
        }
        for request in &mut item.requests {
            protect_auth(&mut request.auth, &vault)?;
        }
    }
    // RES-16: snapshot request auth must also stay encrypted at rest.
    for snapshot in &mut state.snapshots {
        protect_auth(&mut snapshot.request.auth, &vault)?;
    }
    // COL-13: history snapshots carry full collection credentials / secrets.
    for version in &mut state.collection_versions {
        protect_collection(&mut version.collection, &vault)?;
    }
    // REQ-15: cookie values can be bearer-like session tokens; encrypt them too.
    for cookie in &mut state.cookies {
        protect_value(&mut cookie.value, &vault)?;
    }
    // COL-01: every workspace keeps its own copy of collections / environments
    // / history; protect all of them, not only the active top-level snapshot.
    for workspace in &mut state.workspaces {
        for env in &mut workspace.environments {
            for var in &mut env.variables {
                if var.secret {
                    protect_value(&mut var.value, &vault)?;
                    if let Some(initial) = &mut var.initial_value {
                        protect_value(initial, &vault)?;
                    }
                }
            }
        }
        for var in &mut workspace.globals {
            if var.secret {
                protect_value(&mut var.value, &vault)?;
                if let Some(initial) = &mut var.initial_value {
                    protect_value(initial, &vault)?;
                }
            }
        }
        for collection in &mut workspace.collections {
            protect_collection(collection, &vault)?;
        }
        for entry in &mut workspace.history {
            if let Some(request) = &mut entry.request {
                protect_auth(&mut request.auth, &vault)?;
            }
        }
        for item in &mut workspace.trash {
            if let Some(collection) = &mut item.collection {
                protect_collection(collection, &vault)?;
            }
            for request in &mut item.requests {
                protect_auth(&mut request.auth, &vault)?;
            }
        }
        for snapshot in &mut workspace.snapshots {
            protect_auth(&mut snapshot.request.auth, &vault)?;
        }
        for version in &mut workspace.collection_versions {
            protect_collection(&mut version.collection, &vault)?;
        }
    }
    Ok(())
}

/// Decrypt all protected credentials in `state` after loading it from disk.
pub(crate) fn unprotect_state(state: &mut AppStateData, dir: &Path) {
    let vault = match platform::Vault::load_or_create(dir) {
        Ok(vault) => vault,
        Err(err) => {
            eprintln!("apilogue: 无法初始化凭据解密：{err}");
            return;
        }
    };
    unprotect_auth(&mut state.auth, &vault);
    unprotect_value(&mut state.webdav.password, &vault);
    unprotect_value(&mut state.webdav.e2e_password, &vault);
    unprotect_value(&mut state.network.proxy_password, &vault);
    unprotect_value(&mut state.network.client_cert_password, &vault);
    unprotect_value(&mut state.mock.identity_password, &vault);
    unprotect_value(&mut state.messaging.mqtt.password, &vault);
    for env in &mut state.environments {
        for var in &mut env.variables {
            if var.secret {
                unprotect_value(&mut var.value, &vault);
                if let Some(initial) = &mut var.initial_value {
                    unprotect_value(initial, &vault);
                }
            }
        }
    }
    for var in &mut state.globals {
        if var.secret {
            unprotect_value(&mut var.value, &vault);
            if let Some(initial) = &mut var.initial_value {
                unprotect_value(initial, &vault);
            }
        }
    }
    for collection in &mut state.collections {
        unprotect_collection(collection, &vault);
    }
    for entry in &mut state.history {
        if let Some(request) = &mut entry.request {
            unprotect_auth(&mut request.auth, &vault);
        }
    }
    for item in &mut state.trash {
        if let Some(collection) = &mut item.collection {
            unprotect_collection(collection, &vault);
        }
        for request in &mut item.requests {
            unprotect_auth(&mut request.auth, &vault);
        }
    }
    for snapshot in &mut state.snapshots {
        unprotect_auth(&mut snapshot.request.auth, &vault);
    }
    for version in &mut state.collection_versions {
        unprotect_collection(&mut version.collection, &vault);
    }
    for cookie in &mut state.cookies {
        unprotect_value(&mut cookie.value, &vault);
    }
    for workspace in &mut state.workspaces {
        for env in &mut workspace.environments {
            for var in &mut env.variables {
                if var.secret {
                    unprotect_value(&mut var.value, &vault);
                    if let Some(initial) = &mut var.initial_value {
                        unprotect_value(initial, &vault);
                    }
                }
            }
        }
        for var in &mut workspace.globals {
            if var.secret {
                unprotect_value(&mut var.value, &vault);
                if let Some(initial) = &mut var.initial_value {
                    unprotect_value(initial, &vault);
                }
            }
        }
        for collection in &mut workspace.collections {
            unprotect_collection(collection, &vault);
        }
        for entry in &mut workspace.history {
            if let Some(request) = &mut entry.request {
                unprotect_auth(&mut request.auth, &vault);
            }
        }
        for item in &mut workspace.trash {
            if let Some(collection) = &mut item.collection {
                unprotect_collection(collection, &vault);
            }
            for request in &mut item.requests {
                unprotect_auth(&mut request.auth, &vault);
            }
        }
        for snapshot in &mut workspace.snapshots {
            unprotect_auth(&mut snapshot.request.auth, &vault);
        }
        for version in &mut workspace.collection_versions {
            unprotect_collection(&mut version.collection, &vault);
        }
    }
}
