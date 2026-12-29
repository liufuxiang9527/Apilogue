//! SEC-10 Proxy Auto-Config (PAC) evaluation.
//!
//! Runs a user / system supplied PAC script in a fresh QuickJS sandbox with a
//! 3 second timeout and 16 MB memory cap, supplies the standard PAC helper
//! functions and returns the raw `FindProxyForURL(url, host)` result string
//! (e.g. `"PROXY 127.0.0.1:7890; DIRECT"`). Directive parsing lives in
//! `apilogue-http::parse_pac_result`.

use std::net::{IpAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rquickjs::{Context, Function, Runtime};

const PAC_HELPERS_JS: &str = r#"
function isPlainHostName(host) {
  return String(host).indexOf('.') === -1;
}
function dnsDomainIs(host, domain) {
  host = String(host); domain = String(domain);
  return host.length >= domain.length &&
    host.substring(host.length - domain.length) === domain;
}
function localHostOrDomainIs(host, hostdom) {
  host = String(host); hostdom = String(hostdom);
  return host === hostdom || hostdom.indexOf(host + '.') === 0;
}
function dnsDomainLevels(host) {
  return (String(host).match(/\./g) || []).length;
}
function shExpMatch(str, shexp) {
  str = String(str); shexp = String(shexp);
  var re = '^' + shexp.replace(/[.+^${}()|[\]\\]/g, '\\$&')
    .replace(/\*/g, '.*').replace(/\?/g, '.') + '$';
  return new RegExp(re).test(str);
}
function dnsResolve(host) {
  var r = __apilogueDnsResolve(String(host));
  return r === '' ? null : r;
}
function isResolvable(host) {
  return dnsResolve(host) !== null;
}
function myIpAddress() {
  return __apilogueMyIp();
}
function isInNet(host, pattern, mask) {
  var ip = String(host);
  if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(ip)) {
    ip = dnsResolve(host);
    if (!ip) return false;
  }
  function toInt(addr) {
    var parts = String(addr).split('.');
    if (parts.length !== 4) return null;
    var n = 0;
    for (var i = 0; i < 4; i++) {
      var p = Number(parts[i]);
      if (!(p >= 0 && p <= 255)) return null;
      n = n * 256 + p;
    }
    return n;
  }
  var a = toInt(ip), p = toInt(pattern), m = toInt(mask);
  if (a === null || p === null || m === null) return false;
  return (a & m) === (p & m);
}
function weekdayRange() { return true; }
function dateRange() { return true; }
function timeRange() { return true; }
"#;

fn resolve_host_ipv4(host: &str) -> String {
    let host = host.trim();
    if host.is_empty() {
        return String::new();
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return ip.to_string();
    }
    if let Ok(mut addrs) = (host, 0u16).to_socket_addrs() {
        if let Some(addr) = addrs.next() {
            return addr.ip().to_string();
        }
    }
    String::new()
}

/// Evaluate `FindProxyForURL(url, host)` for `url` in a fresh QuickJS sandbox.
pub fn evaluate_pac_script(script: &str, url: &str) -> Result<String, String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("无法解析目标 URL：{e}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "目标 URL 缺少主机名，无法执行 PAC".to_string())?
        .to_string();
    let runtime = Runtime::new().map_err(|e| format!("无法初始化 PAC 运行时：{e}"))?;
    runtime.set_memory_limit(16 * 1024 * 1024);
    let deadline = Instant::now() + Duration::from_millis(3000);
    let timed_out = Arc::new(AtomicBool::new(false));
    let flag = timed_out.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        if Instant::now() >= deadline {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    })));
    let context = Context::full(&runtime).map_err(|e| format!("无法初始化 PAC 上下文：{e}"))?;
    let url_literal = serde_json::to_string(url).map_err(|e| format!("URL 编码失败：{e}"))?;
    let host_literal =
        serde_json::to_string(&host).map_err(|e| format!("主机编码失败：{e}"))?;
    let outcome = context.with(|ctx| -> Result<String, String> {
        let dns = Function::new(ctx.clone(), |host: String| -> String {
            resolve_host_ipv4(&host)
        })
        .map_err(|e| format!("无法注入 PAC DNS 辅助：{e}"))?;
        ctx.globals()
            .set("__apilogueDnsResolve", dns)
            .map_err(|e| format!("无法注入 PAC DNS 辅助：{e}"))?;
        let my_ip = Function::new(ctx.clone(), || -> String { "127.0.0.1".to_string() })
            .map_err(|e| format!("无法注入 PAC myIpAddress：{e}"))?;
        ctx.globals()
            .set("__apilogueMyIp", my_ip)
            .map_err(|e| format!("无法注入 PAC myIpAddress：{e}"))?;
        ctx.eval::<(), _>(PAC_HELPERS_JS)
            .map_err(|e| format!("PAC 内置函数初始化失败：{e}"))?;
        ctx.eval::<(), _>(script)
            .map_err(|e| format!("PAC 脚本执行失败：{e}"))?;
        let expr = format!(
            "if (typeof FindProxyForURL !== 'function') {{ throw new Error('PAC 脚本未定义 FindProxyForURL'); }} String(FindProxyForURL({url_literal}, {host_literal}))"
        );
        ctx.eval::<String, _>(expr)
            .map_err(|e| format!("PAC FindProxyForURL 执行失败：{e}"))
    });
    runtime.set_interrupt_handler(None);
    if timed_out.load(Ordering::SeqCst) {
        return Err("PAC 脚本执行超时（>3000ms）".to_string());
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::evaluate_pac_script;

    const SAMPLE_PAC: &str = r#"
function FindProxyForURL(url, host) {
  if (isPlainHostName(host) || dnsDomainIs(host, ".internal")) {
    return "DIRECT";
  }
  if (shExpMatch(url, "https://*.example.com/*")) {
    return "PROXY 127.0.0.1:7890; DIRECT";
  }
  if (isInNet(host, "10.0.0.0", "255.0.0.0")) {
    return "PROXY proxy.corp:8080";
  }
  return "DIRECT";
}
"#;

    #[test]
    fn pac_helpers_and_find_proxy_for_url_are_evaluated() {
        assert_eq!(
            evaluate_pac_script(SAMPLE_PAC, "http://intranet/path").unwrap(),
            "DIRECT"
        );
        assert_eq!(
            evaluate_pac_script(SAMPLE_PAC, "http://svc.internal/x").unwrap(),
            "DIRECT"
        );
        assert_eq!(
            evaluate_pac_script(SAMPLE_PAC, "https://api.example.com/v1/users").unwrap(),
            "PROXY 127.0.0.1:7890; DIRECT"
        );
        assert_eq!(
            evaluate_pac_script(SAMPLE_PAC, "http://10.2.3.4:8080/health").unwrap(),
            "PROXY proxy.corp:8080"
        );
        assert_eq!(
            evaluate_pac_script(SAMPLE_PAC, "https://other.org/").unwrap(),
            "DIRECT"
        );

        // A script without FindProxyForURL reports a readable error.
        let err = evaluate_pac_script("var x = 1;", "https://example.com").unwrap_err();
        assert!(err.contains("FindProxyForURL"), "{err}");
        // Syntax errors and URLs without host are reported.
        assert!(evaluate_pac_script("function {", "https://example.com").is_err());
        assert!(evaluate_pac_script(SAMPLE_PAC, "not a url").is_err());
    }
}
