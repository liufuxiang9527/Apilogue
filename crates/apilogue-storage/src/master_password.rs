//! SEC-01 optional master password helpers.
//!
//! The master password gates application access on startup / after manual
//! locking. Only a random salt and PBKDF2-HMAC-SHA256 verifier are stored;
//! the plaintext password is never persisted. Credential fields continue to
//! use the platform credential protection (Windows DPAPI / AES-256-GCM).

use crate::SecuritySettingsData;
use base64::Engine as _;
use ring::rand::SecureRandom;
use ring::{constant_time, pbkdf2, rand::SystemRandom};
use std::num::NonZeroU32;

pub const MASTER_PASSWORD_MIN_CHARS: usize = 8;
pub const MASTER_PASSWORD_MAX_CHARS: usize = 256;
pub const MASTER_PASSWORD_DEFAULT_ITERATIONS: u32 = 100_000;
const SALT_BYTES: usize = 16;
const HASH_BYTES: usize = 32;

fn derive(password: &str, salt: &[u8], iterations: u32, out: &mut [u8]) {
    let iterations = NonZeroU32::new(iterations.clamp(1_000, 2_000_000))
        .unwrap_or_else(|| NonZeroU32::new(MASTER_PASSWORD_DEFAULT_ITERATIONS).unwrap());
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        password.as_bytes(),
        out,
    );
}

/// Validate a new master password and its confirmation field.
pub fn master_password_validation_error(password: &str, confirm: &str) -> Option<String> {
    let count = password.chars().count();
    if count < MASTER_PASSWORD_MIN_CHARS {
        return Some(format!(
            "主密码至少需要 {MASTER_PASSWORD_MIN_CHARS} 个字符"
        ));
    }
    if count > MASTER_PASSWORD_MAX_CHARS {
        return Some(format!(
            "主密码不能超过 {MASTER_PASSWORD_MAX_CHARS} 个字符"
        ));
    }
    if password != confirm {
        return Some("两次输入的主密码不一致".into());
    }
    None
}

/// SEC-01: create salt + PBKDF2 verifier for a new master password.
pub fn create_security_settings(password: &str) -> Result<SecuritySettingsData, String> {
    if password.chars().count() < MASTER_PASSWORD_MIN_CHARS {
        return Err(format!(
            "主密码至少需要 {MASTER_PASSWORD_MIN_CHARS} 个字符"
        ));
    }
    if password.chars().count() > MASTER_PASSWORD_MAX_CHARS {
        return Err(format!(
            "主密码不能超过 {MASTER_PASSWORD_MAX_CHARS} 个字符"
        ));
    }
    let mut salt = [0u8; SALT_BYTES];
    SystemRandom::new()
        .fill(&mut salt)
        .map_err(|_| "无法生成主密码随机盐".to_string())?;
    let mut hash = [0u8; HASH_BYTES];
    derive(
        password,
        &salt,
        MASTER_PASSWORD_DEFAULT_ITERATIONS,
        &mut hash,
    );
    Ok(SecuritySettingsData {
        master_password_enabled: true,
        master_password_salt: base64::engine::general_purpose::STANDARD.encode(salt),
        master_password_hash: base64::engine::general_purpose::STANDARD.encode(hash),
        master_password_iterations: MASTER_PASSWORD_DEFAULT_ITERATIONS,
    })
}

/// SEC-01: verify a password against the stored PBKDF2 verifier.
pub fn verify_security_password(security: &SecuritySettingsData, password: &str) -> bool {
    if !security.master_password_enabled {
        return true;
    }
    let Ok(salt) = base64::engine::general_purpose::STANDARD
        .decode(security.master_password_salt.trim())
    else {
        return false;
    };
    let Ok(expected) = base64::engine::general_purpose::STANDARD
        .decode(security.master_password_hash.trim())
    else {
        return false;
    };
    if salt.is_empty() || expected.is_empty() {
        return false;
    }
    let mut actual = vec![0u8; expected.len()];
    derive(
        password,
        &salt,
        if security.master_password_iterations == 0 {
            MASTER_PASSWORD_DEFAULT_ITERATIONS
        } else {
            security.master_password_iterations
        },
        &mut actual,
    );
    constant_time::verify_slices_are_equal(&actual, &expected).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AppStateData;

    #[test]
    fn master_password_hash_verifies_and_roundtrips_locally() {
        assert_eq!(
            master_password_validation_error("short", "short").as_deref(),
            Some("主密码至少需要 8 个字符")
        );
        assert_eq!(
            master_password_validation_error("long-enough-pass", "other-pass").as_deref(),
            Some("两次输入的主密码不一致")
        );
        assert!(master_password_validation_error("long-enough-pass", "long-enough-pass").is_none());
        assert!(create_security_settings("short").is_err());

        let settings = create_security_settings("correct-horse-42").unwrap();
        assert!(settings.master_password_enabled);
        assert_eq!(settings.master_password_iterations, 100_000);
        assert!(!settings.master_password_salt.is_empty());
        assert!(!settings.master_password_hash.is_empty());
        assert!(!settings.master_password_hash.contains("correct-horse-42"));
        assert!(verify_security_password(&settings, "correct-horse-42"));
        assert!(!verify_security_password(&settings, "wrong-horse-42"));
        assert!(verify_security_password(&SecuritySettingsData::default(), "anything"));

        let mut malformed = settings.clone();
        malformed.master_password_hash = "not-base64!!!".into();
        assert!(!verify_security_password(&malformed, "correct-horse-42"));

        let dir = std::env::temp_dir().join(format!(
            "apilogue-storage-test-{}-master-password",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut state = AppStateData::default();
        state.security = settings.clone();
        crate::save_state(&dir, &state).unwrap();
        let raw = std::fs::read_to_string(dir.join("state.json")).unwrap();
        assert!(!raw.contains("correct-horse-42"));
        let loaded = crate::load_state(&dir).unwrap();
        assert_eq!(loaded.security, settings);
        assert!(verify_security_password(
            &loaded.security,
            "correct-horse-42"
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
