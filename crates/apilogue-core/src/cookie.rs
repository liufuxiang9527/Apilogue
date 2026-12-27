//! Cookie parsing, storage rules and an in-memory Cookie Jar (REQ-15).
//!
//! This module implements the subset of RFC 6265 needed by Apilogue's local
//! cookie jar: parsing `Set-Cookie` headers, matching cookies by host / path /
//! Secure / expiry and merging updated cookies back into the jar. It is
//! UI-free and network-free so both the app and tests can share it.

use std::net::IpAddr;
use url::Url;

/// One stored cookie. `domain` is lowercase without a leading dot; when
/// `host_only` is true it matches exactly that host, otherwise subdomains also
/// match. `expires_at` is Unix seconds (None = session cookie).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub host_only: bool,
    pub path: String,
    pub expires_at: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
    pub created_at: i64,
}

fn request_parts(request_url: &str) -> Option<(String, String, String)> {
    let url = Url::parse(request_url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    let path = if url.path().is_empty() {
        "/".to_string()
    } else {
        url.path().to_string()
    };
    Some((url.scheme().to_ascii_lowercase(), host, path))
}

/// Whether `name` is a valid cookie name (HTTP token, used by Set-Cookie and
/// manual Cookie Jar entries).
pub fn is_valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| {
            (0x21..=0x7e).contains(&b)
                && !matches!(
                    b,
                    b'(' | b')' | b'<' | b'>' | b'@' | b',' | b';' | b':' | b'\\' | b'"' | b'/'
                        | b'[' | b']' | b'?' | b'=' | b'{' | b'}'
                )
        })
}

fn has_control(value: &str) -> bool {
    value
        .bytes()
        .any(|b| b == b'\r' || b == b'\n' || b == 0 || b < 0x20 && b != b'\t')
}

fn is_ip_host(host: &str) -> bool {
    let bare = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    bare.parse::<IpAddr>().is_ok()
}

/// Host suffix match used for the `Domain` attribute (RFC 6265 §5.1.3).
fn domain_includes_host(host: &str, domain: &str) -> bool {
    if host == domain {
        true
    } else if is_ip_host(host) {
        false
    } else {
        host.ends_with(&format!(".{domain}"))
    }
}

fn cookie_domain_matches(host: &str, cookie: &Cookie) -> bool {
    if cookie.host_only {
        host == cookie.domain
    } else {
        domain_includes_host(host, &cookie.domain)
    }
}

fn cookie_path_matches(request_path: &str, cookie_path: &str) -> bool {
    let request_path = if request_path.is_empty() {
        "/"
    } else {
        request_path
    };
    if request_path == cookie_path {
        return true;
    }
    if let Some(rest) = request_path.strip_prefix(cookie_path) {
        if cookie_path.ends_with('/') {
            return true;
        }
        if rest.starts_with('/') {
            return true;
        }
    }
    false
}

/// Default cookie path for a request path (RFC 6265 §5.1.4).
pub fn default_cookie_path(request_path: &str) -> String {
    if request_path.is_empty() || !request_path.starts_with('/') {
        return "/".to_string();
    }
    if request_path.matches('/').count() <= 1 {
        return "/".to_string();
    }
    match request_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(pos) => request_path[..pos].to_string(),
    }
}

fn month_number(token: &str) -> Option<u32> {
    if token.len() < 3 {
        return None;
    }
    match token[..3].to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_time_token(token: &str) -> Option<(i64, i64, i64)> {
    let mut parts = token.split(':');
    let hour = parts.next()?.parse::<i64>().ok()?;
    let minute = parts.next()?.parse::<i64>().ok()?;
    let second = parts.next()?.parse::<i64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((hour, minute, second))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days since 1970-01-01 for a proleptic Gregorian date.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 {
        month as i64 - 3
    } else {
        month as i64 + 9
    };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Parse common HTTP cookie expiry dates (IMF-fixdate, RFC 850 and asctime).
fn parse_http_date(value: &str) -> Option<i64> {
    let cleaned: String = value
        .chars()
        .map(|c| if c == ',' || c == '-' { ' ' } else { c })
        .collect();
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let month_pos = tokens
        .iter()
        .position(|t| month_number(t).is_some())?;
    let month = month_number(tokens[month_pos])?;
    let time_idx = tokens
        .iter()
        .position(|t| parse_time_token(t).is_some())?;
    let (hour, minute, second) = parse_time_token(tokens[time_idx])?;
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=59).contains(&second) {
        return None;
    }

    let year = tokens
        .iter()
        .enumerate()
        .find_map(|(i, t)| {
            if i == month_pos || i == time_idx {
                return None;
            }
            if t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit()) {
                t.parse::<i64>().ok()
            } else {
                None
            }
        })
        .or_else(|| {
            tokens
                .iter()
                .enumerate()
                .skip(month_pos + 1)
                .take_while(|(i, _)| *i < time_idx)
                .find_map(|(_, t)| {
                    if t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit()) {
                        let n = t.parse::<i64>().ok()?;
                        Some(if n <= 68 { 2000 + n } else { 1900 + n })
                    } else {
                        None
                    }
                })
        })
        .or_else(|| {
            tokens.iter().enumerate().find_map(|(i, t)| {
                if i == month_pos || i == time_idx {
                    return None;
                }
                if t.len() == 2 && t.bytes().all(|b| b.is_ascii_digit()) {
                    let n = t.parse::<i64>().ok()?;
                    Some(if n <= 68 { 2000 + n } else { 1900 + n })
                } else {
                    None
                }
            })
        })?;

    let year_pos = tokens
        .iter()
        .position(|t| t.parse::<i64>().ok() == Some(year))
        .unwrap_or(usize::MAX);
    let day = tokens.iter().enumerate().find_map(|(i, t)| {
        if i == month_pos || i == time_idx || i == year_pos {
            return None;
        }
        if (1..=2).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) {
            let day = t.parse::<u32>().ok()?;
            if (1..=31).contains(&day) {
                Some(day)
            } else {
                None
            }
        } else {
            None
        }
    })?;
    if year < 1601 || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Parse one `Set-Cookie` header in the context of `request_url` at `now`.
/// Returns `None` for invalid headers or cookies whose `Domain` does not match
/// the request host.
pub fn parse_set_cookie(header: &str, request_url: &str, now: i64) -> Option<Cookie> {
    let (_, host, request_path) = request_parts(request_url)?;
    let mut segments = header.split(';');
    let first = segments.next()?.trim();
    if first.is_empty() {
        return None;
    }
    let (name, value) = match first.split_once('=') {
        Some((name, value)) => (name.trim(), value.trim()),
        None => (first, ""),
    };
    if !is_valid_cookie_name(name) || has_control(value) {
        return None;
    }

    let mut domain_attr: Option<String> = None;
    let mut path_attr: Option<String> = None;
    let mut expires_attr: Option<i64> = None;
    let mut max_age: Option<i64> = None;
    let mut secure = false;
    let mut http_only = false;
    let mut same_site: Option<String> = None;

    for segment in segments {
        let attr = segment.trim();
        if attr.is_empty() {
            continue;
        }
        let (key, val) = match attr.split_once('=') {
            Some((key, val)) => (key.trim(), val.trim()),
            None => (attr, ""),
        };
        match key.to_ascii_lowercase().as_str() {
            "domain" => {
                let domain = val
                    .trim_start_matches('.')
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if !domain.is_empty() {
                    domain_attr = Some(domain);
                }
            }
            "path" => {
                if val.starts_with('/') {
                    path_attr = Some(val.to_string());
                }
            }
            "expires" => {
                if let Some(ts) = parse_http_date(val) {
                    expires_attr = Some(ts);
                }
            }
            "max-age" => {
                if let Ok(secs) = val.parse::<i64>() {
                    max_age = Some(secs);
                }
            }
            "secure" => secure = true,
            "httponly" => http_only = true,
            "samesite" => match val.to_ascii_lowercase().as_str() {
                "strict" => same_site = Some("Strict".to_string()),
                "lax" => same_site = Some("Lax".to_string()),
                "none" => same_site = Some("None".to_string()),
                _ => {}
            },
            _ => {}
        }
    }

    let (domain, host_only) = match domain_attr {
        Some(domain) => {
            if !domain_includes_host(&host, &domain) {
                return None;
            }
            (domain, false)
        }
        None => (host, true),
    };
    let path = path_attr.unwrap_or_else(|| default_cookie_path(&request_path));
    let expires_at = match max_age {
        Some(secs) => Some(if secs <= 0 { 0 } else { now.saturating_add(secs) }),
        None => expires_attr,
    };
    Some(Cookie {
        name: name.to_string(),
        value: value.to_string(),
        domain,
        host_only,
        path,
        expires_at,
        secure,
        http_only,
        same_site,
        created_at: now,
    })
}

/// Cookies that apply to `url` at `now`, ordered for the `Cookie` header
/// (longer paths first, then older cookies first).
pub fn cookies_for_url(jar: &[Cookie], url: &str, now: i64) -> Vec<Cookie> {
    let Ok(parsed) = Url::parse(url) else {
        return Vec::new();
    };
    let scheme = parsed.scheme().to_ascii_lowercase();
    let Some(host) = parsed.host_str() else {
        return Vec::new();
    };
    let host = host.to_ascii_lowercase();
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    let mut matches: Vec<Cookie> = jar
        .iter()
        .filter(|c| c.expires_at.is_none_or(|t| t > now))
        .filter(|c| cookie_domain_matches(&host, c))
        .filter(|c| cookie_path_matches(path, &c.path))
        .filter(|c| !c.secure || scheme == "https")
        .cloned()
        .collect();
    matches.sort_by(|a, b| {
        b.path
            .len()
            .cmp(&a.path.len())
            .then(a.created_at.cmp(&b.created_at))
            .then(a.name.cmp(&b.name))
    });
    matches
}

/// Format matching cookies as a `Cookie` header value (`name=value; ...`).
pub fn build_cookie_header(cookies: &[Cookie]) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    for cookie in cookies {
        if cookie.name.is_empty()
            || !is_valid_cookie_name(&cookie.name)
            || has_control(&cookie.value)
        {
            continue;
        }
        parts.push(format!("{}={}", cookie.name, cookie.value));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("; "))
    }
}

/// Insert / replace a cookie keyed by `(name, domain, path)`. An already
/// expired cookie removes the existing entry instead (Max-Age=0 deletion).
/// Returns true when the jar changed.
pub fn store_cookie(jar: &mut Vec<Cookie>, mut cookie: Cookie, now: i64) -> bool {
    let expired = cookie.expires_at.is_some_and(|t| t <= now);
    let position = jar.iter().position(|c| {
        c.name == cookie.name && c.domain == cookie.domain && c.path == cookie.path
    });
    if expired {
        return match position {
            Some(index) => {
                jar.remove(index);
                true
            }
            None => false,
        };
    }
    match position {
        Some(index) => {
            cookie.created_at = jar[index].created_at;
            jar[index] = cookie;
            true
        }
        None => {
            jar.push(cookie);
            true
        }
    }
}

/// Remove cookies whose expiry time has passed. Returns how many were removed.
pub fn prune_expired_cookies(jar: &mut Vec<Cookie>, now: i64) -> usize {
    let before = jar.len();
    jar.retain(|c| c.expires_at.is_none_or(|t| t > now));
    before - jar.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str, domain: &str, host_only: bool, path: &str) -> Cookie {
        Cookie {
            name: name.to_string(),
            value: value.to_string(),
            domain: domain.to_string(),
            host_only,
            path: path.to_string(),
            expires_at: None,
            secure: false,
            http_only: false,
            same_site: None,
            created_at: 1,
        }
    }

    #[test]
    fn parse_set_cookie_reads_attributes_and_defaults() {
        let parsed = parse_set_cookie(
            "sid=abc123; Path=/app; Domain=.Example.COM; Max-Age=3600; Secure; HttpOnly; SameSite=Lax",
            "https://api.example.com:8443/app/login",
            1000,
        )
        .expect("cookie should parse");
        assert_eq!(parsed.name, "sid");
        assert_eq!(parsed.value, "abc123");
        assert_eq!(parsed.domain, "example.com");
        assert!(!parsed.host_only);
        assert_eq!(parsed.path, "/app");
        assert_eq!(parsed.expires_at, Some(4600));
        assert!(parsed.secure);
        assert!(parsed.http_only);
        assert_eq!(parsed.same_site.as_deref(), Some("Lax"));
        assert_eq!(parsed.created_at, 1000);

        // No Domain -> host-only; no Path -> default directory of the request.
        let session = parse_set_cookie("theme=dark", "http://localhost:8080/users/42/profile", 1000)
            .expect("session cookie should parse");
        assert_eq!(session.domain, "localhost");
        assert!(session.host_only);
        assert_eq!(session.path, "/users/42");
        assert_eq!(session.expires_at, None);

        // Domain must include the request host; IP hosts cannot use suffix Domains.
        assert!(parse_set_cookie("x=1; Domain=evil.com", "https://api.example.com/", 1000).is_none());
        assert!(parse_set_cookie("x=1; Domain=0.0.1", "http://127.0.0.1/", 1000).is_none());
        assert!(parse_set_cookie("bad name=1", "http://127.0.0.1/", 1000).is_none());

        // Max-Age wins over Expires, and zero / negative means immediate expiry.
        let expires = parse_set_cookie(
            "y=1; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
            "https://a.test/",
            1000,
        )
        .unwrap();
        assert_eq!(expires.expires_at, Some(1_445_412_480));
        let deleted = parse_set_cookie(
            "y=; Max-Age=0; Expires=Wed, 21 Oct 2099 07:28:00 GMT",
            "https://a.test/",
            1000,
        )
        .unwrap();
        assert_eq!(deleted.expires_at, Some(0));

        assert_eq!(default_cookie_path("/"), "/");
        assert_eq!(default_cookie_path("/users"), "/");
        assert_eq!(default_cookie_path("/users/1/posts"), "/users/1");
        assert_eq!(default_cookie_path("/users/"), "/users");
    }

    #[test]
    fn cookies_for_url_matches_domain_path_and_secure() {
        let mut jar = vec![
            cookie("sid", "abc", "example.com", false, "/"),
            cookie("pref", "dark", "api.example.com", true, "/app"),
            cookie("sec", "s", "api.example.com", true, "/"),
            cookie("old", "x", "api.example.com", true, "/"),
        ];
        jar[0].created_at = 1;
        jar[1].created_at = 2;
        jar[2].secure = true;
        jar[2].created_at = 3;
        jar[3].expires_at = Some(50);

        let https = cookies_for_url(&jar, "https://api.example.com/app/page", 100);
        let header = build_cookie_header(&https).unwrap();
        // Longer path first, then older cookies first; expired cookie excluded.
        assert_eq!(header, "pref=dark; sid=abc; sec=s");

        // Secure cookies never travel over plain HTTP.
        let http = cookies_for_url(&jar, "http://api.example.com/app/page", 100);
        assert_eq!(build_cookie_header(&http).unwrap(), "pref=dark; sid=abc");

        // Domain cookie reaches subdomains; host-only cookie does not.
        let sibling = cookies_for_url(&jar, "https://web.example.com/app/x", 100);
        assert_eq!(build_cookie_header(&sibling).unwrap(), "sid=abc");

        // Path boundary: `/app` does not match `/application`; lookalike hosts fail.
        let boundary = cookies_for_url(&jar, "https://api.example.com/application", 100);
        assert_eq!(build_cookie_header(&boundary).unwrap(), "sid=abc; sec=s");
        assert!(cookies_for_url(&jar, "https://evil-example.com/", 100).is_empty());
        assert!(cookies_for_url(&jar, "not a url", 100).is_empty());
    }

    #[test]
    fn store_cookie_replaces_deletes_and_prunes_expired() {
        let mut jar: Vec<Cookie> = Vec::new();
        let mut first = cookie("sid", "one", "a.test", true, "/");
        first.created_at = 10;
        assert!(store_cookie(&mut jar, first, 10));

        let mut replacement = cookie("sid", "two", "a.test", true, "/");
        replacement.created_at = 99;
        replacement.http_only = true;
        assert!(store_cookie(&mut jar, replacement, 20));
        assert_eq!(jar.len(), 1);
        assert_eq!(jar[0].value, "two");
        assert_eq!(jar[0].created_at, 10, "creation time is preserved on replace");
        assert!(jar[0].http_only);

        // Same name with a different path is stored separately.
        assert!(store_cookie(&mut jar, cookie("sid", "scoped", "a.test", true, "/admin"), 21));
        assert_eq!(jar.len(), 2);

        // Max-Age=0 deletes the matching entry (even if already absent -> no change).
        let deletion = parse_set_cookie("sid=; Max-Age=0; Path=/", "http://a.test/", 30).unwrap();
        assert!(store_cookie(&mut jar, deletion, 30));
        assert_eq!(jar.len(), 1);
        let absent = parse_set_cookie("sid=; Max-Age=0; Path=/nope", "http://a.test/", 30).unwrap();
        assert!(!store_cookie(&mut jar, absent, 30));

        // Expired entries are pruned; session cookies survive.
        jar.push(Cookie {
            expires_at: Some(40),
            ..cookie("gone", "x", "a.test", true, "/")
        });
        assert_eq!(prune_expired_cookies(&mut jar, 50), 1);
        assert_eq!(jar.len(), 1);
        assert_eq!(jar[0].name, "sid");
    }
}
