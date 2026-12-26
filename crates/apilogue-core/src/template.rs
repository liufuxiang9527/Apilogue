//! `{{variable}}` template resolution (ENV-04 / ENV-12).
//!
//! Undefined variables are kept verbatim and reported once so the UI can warn
//! before sending the request.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateResult {
    pub text: String,
    /// Names of undefined variables, in first-appearance order (duplicates removed).
    pub missing: Vec<String>,
}

pub fn resolve_template(input: &str, vars: &BTreeMap<String, String>) -> TemplateResult {
    if !input.contains("{{") {
        return TemplateResult {
            text: input.to_string(),
            missing: Vec::new(),
        };
    }

    let mut text = String::with_capacity(input.len() + 16);
    let mut missing: Vec<String> = Vec::new();
    let mut rest = input;

    while let Some(start) = rest.find("{{") {
        text.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(end) = after_open.find("}}") else {
            // Unclosed placeholder: keep the remainder untouched.
            text.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let raw = &after_open[..end];
        let name = raw.trim();
        if name.is_empty() {
            text.push_str("{{");
            text.push_str(raw);
            text.push_str("}}");
        } else if let Some(value) = vars.get(name) {
            text.push_str(value);
        } else if let Some(value) = dynamic_value(name) {
            text.push_str(&value);
        } else {
            text.push_str("{{");
            text.push_str(raw);
            text.push_str("}}");
            if !missing.iter().any(|m| m == name) {
                missing.push(name.to_string());
            }
        }
        rest = &after_open[end + 2..];
    }
    text.push_str(rest);

    TemplateResult { text, missing }
}

/* ----------------------------- dynamic variables (ENV-05) ----------------------------- */

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Resolve Postman-style predefined dynamic variables (`{{$guid}}`,
/// `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`,
/// `{{$randomAlphaNumeric}}`, `{{$randomEmail}}`, `{{$randomFirstName}}`, ...).
pub fn dynamic_value(name: &str) -> Option<String> {
    if !name.starts_with('$') {
        return None;
    }
    let value = match name {
        "$guid" | "$randomUUID" => uuid_v4(),
        "$timestamp" => unix_secs().to_string(),
        "$isoTimestamp" => iso_timestamp(unix_secs()),
        "$randomInt" => (next_u64() % 1001).to_string(),
        "$randomAlphaNumeric" => {
            const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
            let c = CHARS[(next_u64() as usize) % CHARS.len()] as char;
            c.to_string()
        }
        "$randomBoolean" => {
            if next_u64() & 1 == 0 { "true" } else { "false" }.to_string()
        }
        "$randomEmail" => format!("user_{:08x}@example.com", (next_u64() & 0xffff_ffff) as u32),
        "$randomFirstName" => pick(FIRST_NAMES),
        "$randomLastName" => pick(LAST_NAMES),
        "$randomFullName" => format!("{} {}", pick(FIRST_NAMES), pick(LAST_NAMES)),
        "$randomUserName" => format!("{}_{}", pick(FIRST_NAMES).to_lowercase(), (next_u64() % 1000)),
        "$randomIP" => format!(
            "{}.{}.{}.{}",
            next_u64() % 256,
            next_u64() % 256,
            next_u64() % 256,
            next_u64() % 256
        ),
        "$randomColor" => pick(COLORS).to_string(),
        "$randomHexColor" => format!("#{:06x}", (next_u64() & 0xff_ffff) as u32),
        "$randomPhoneNumber" => format!("{:010}", next_u64() % 10_000_000_000),
        _ => return None,
    };
    Some(value)
}

const FIRST_NAMES: &[&str] = &[
    "Alice", "Bob", "Carol", "David", "Emma", "Frank", "Grace", "Henry", "Ivy", "Jack",
    "Lily", "Michael", "Nina", "Oliver", "Sophia", "Tony",
];
const LAST_NAMES: &[&str] = &[
    "Smith", "Johnson", "Brown", "Taylor", "Miller", "Wilson", "Davis", "Clark", "Lewis",
    "Walker", "Hall", "Young", "King", "Wright",
];
const COLORS: &[&str] = &[
    "red", "green", "blue", "yellow", "orange", "purple", "pink", "cyan", "teal", "gray",
];

fn pick(list: &[&'static str]) -> String {
    list[(next_u64() as usize) % list.len()].to_string()
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Small non-cryptographic PRNG seeded by time + a global counter.
fn next_u64() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = t ^ n;
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn uuid_v4() -> String {
    let hi = next_u64();
    let lo = next_u64();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&hi.to_be_bytes());
    bytes[8..].copy_from_slice(&lo.to_be_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn iso_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(input: &str) -> TemplateResult {
        resolve_template(input, &BTreeMap::new())
    }

    #[test]
    fn dynamic_guid_and_aliases_have_uuid_v4_shape() {
        for token in ["{{$guid}}", "{{$randomUUID}}"] {
            let out = resolve(token);
            assert!(out.missing.is_empty());
            let text = out.text;
            assert_eq!(text.len(), 36, "{text}");
            let parts: Vec<&str> = text.split('-').collect();
            assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![8, 4, 4, 4, 12]);
            assert!(parts[2].starts_with('4'));
            assert!(matches!(parts[3].chars().next(), Some('8' | '9' | 'a' | 'b')));
            assert!(text.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
        }
        assert_ne!(resolve("{{$guid}}").text, resolve("{{$guid}}").text);
    }

    #[test]
    fn dynamic_timestamp_and_iso_timestamp() {
        let ts: u64 = resolve("{{$timestamp}}").text.parse().unwrap();
        assert!(ts > 1_700_000_000);
        let iso = resolve("{{$isoTimestamp}}").text;
        assert_eq!(iso.len(), 24, "{iso}");
        assert!(iso.ends_with(".000Z"));
        assert_eq!(&iso[4..5], "-");
        assert_eq!(&iso[10..11], "T");
        assert_eq!(iso_timestamp(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_timestamp(1_700_000_000), "2023-11-14T22:13:20.000Z");
    }

    #[test]
    fn dynamic_random_values_have_expected_formats() {
        let int: u32 = resolve("{{$randomInt}}").text.parse().unwrap();
        assert!(int <= 1000);
        let an = resolve("{{$randomAlphaNumeric}}").text;
        assert_eq!(an.len(), 1);
        assert!(an.chars().all(|c| c.is_ascii_alphanumeric()));
        let boolean = resolve("{{$randomBoolean}}").text;
        assert!(boolean == "true" || boolean == "false");
        let email = resolve("{{$randomEmail}}").text;
        assert!(email.starts_with("user_") && email.ends_with("@example.com"));
        assert!(!resolve("{{$randomFirstName}}").text.is_empty());
        assert!(!resolve("{{$randomLastName}}").text.is_empty());
        assert!(resolve("{{$randomFullName}}").text.contains(' '));
        assert!(resolve("{{$randomUserName}}").text.contains('_'));
        let ip = resolve("{{$randomIP}}").text;
        assert_eq!(ip.split('.').count(), 4);
        assert!(ip.split('.').all(|p| p.parse::<u16>().unwrap() <= 255));
        assert_eq!(resolve("{{$randomPhoneNumber}}").text.len(), 10);
        let hex = resolve("{{$randomHexColor}}").text;
        assert!(hex.starts_with('#') && hex.len() == 7);
    }

    #[test]
    fn dynamic_mixed_with_variables_and_unknown_dollar_warns() {
        let vars = BTreeMap::from([("base_url".to_string(), "https://api.example.com".to_string())]);
        let out = resolve_template("{{base_url}}/v1/{{$randomInt}}", &vars);
        assert!(out.missing.is_empty());
        assert!(out.text.starts_with("https://api.example.com/v1/"));
        let unknown = resolve("{{$nope}}");
        assert_eq!(unknown.text, "{{$nope}}");
        assert_eq!(unknown.missing, vec!["$nope".to_string()]);
        // User-defined variables take precedence over dynamic names.
        let vars = BTreeMap::from([("$guid".to_string(), "fixed".to_string())]);
        assert_eq!(resolve_template("{{$guid}}", &vars).text, "fixed");
    }
}
