//! JavaScript sandbox for Apilogue Pre-request / Tests scripts (SCR-03/04/06/07/10/14).
//!
//! Each call spins up a fresh QuickJS runtime, injects `pm`, `console` and a
//! Chai-like `expect` (implemented in `prelude.js`), executes the user script
//! with an execution deadline, and collects test results, console logs and
//! environment/global variable mutations back into Rust.

use rquickjs::{Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PRELUDE_JS: &str = include_str!("prelude.js");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPhase {
    PreRequest,
    Tests,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptResponse {
    pub code: u16,
    pub status: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub response_time_ms: u64,
    pub response_size: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptVariables {
    /// Active environment variables (enabled).
    pub environment: BTreeMap<String, String>,
    /// Global variables (enabled).
    pub globals: BTreeMap<String, String>,
    /// Collection variables (reserved; currently empty).
    pub collection: BTreeMap<String, String>,
    /// Current runner data-file row (`pm.iterationData`).
    pub iteration_data: BTreeMap<String, String>,
    /// Local (script-only) variables.
    pub local: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsoleEntry {
    pub level: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub error: Option<String>,
}

/// A variable mutation requested by a script; `value == None` means unset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableMutation {
    /// `environment` | `globals` | `collection` | `variables`
    pub scope: String,
    pub key: String,
    pub value: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptOutcome {
    pub tests: Vec<TestResult>,
    pub logs: Vec<ConsoleEntry>,
    pub mutations: Vec<VariableMutation>,
    /// Uncaught script error / timeout message.
    pub error: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawState {
    #[serde(default)]
    tests: Vec<TestResult>,
    #[serde(default)]
    logs: Vec<ConsoleEntry>,
    #[serde(default)]
    mutations: Vec<VariableMutation>,
    #[serde(default)]
    error: Option<String>,
}

/// Execute a pre-request or test script. Never panics; failures are reported in
/// [`ScriptOutcome::error`].
pub fn run_script(
    script: &str,
    phase: ScriptPhase,
    request: &ScriptRequest,
    response: Option<&ScriptResponse>,
    vars: &ScriptVariables,
    timeout_ms: u64,
) -> ScriptOutcome {
    let mut outcome = ScriptOutcome::default();
    if script.trim().is_empty() {
        return outcome;
    }
    let timeout_ms = timeout_ms.max(50);
    let timed_out = Arc::new(AtomicBool::new(false));

    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            outcome.error = Some(format!("无法初始化脚本运行时：{e}"));
            return outcome;
        }
    };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let flag = timed_out.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        if Instant::now() >= deadline {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    })));
    let context = match Context::full(&runtime) {
        Ok(c) => c,
        Err(e) => {
            outcome.error = Some(format!("无法初始化脚本上下文：{e}"));
            return outcome;
        }
    };

    context.with(|ctx| {
        if let Ok(func) = Function::new(
            ctx.clone(),
            |method: String, url: String, headers_json: String, body: Option<String>| -> String {
                native_send_request(&method, &url, &headers_json, body.as_deref())
            },
        ) {
            let _ = ctx.globals().set("__apilogueSendRequest", func);
        }

        let input = serde_json::json!({
            "phase": match phase {
                ScriptPhase::PreRequest => "prerequest",
                ScriptPhase::Tests => "tests",
            },
            "request": {
                "method": request.method,
                "url": request.url,
                "headers": request.headers.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect::<Vec<_>>(),
                "body": request.body,
            },
            "response": response.map(|r| serde_json::json!({
                "code": r.code,
                "status": r.status,
                "headers": r.headers.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect::<Vec<_>>(),
                "body": r.body,
                "response_time_ms": r.response_time_ms,
                "response_size": r.response_size,
            })),
            "environment": vars.environment,
            "globals": vars.globals,
            "collection": vars.collection,
            "iterationData": vars.iteration_data,
            "variables": vars.local,
        });
        let input_json = serde_json::to_string(&input).unwrap_or_else(|_| "{}".to_string());
        if let Err(e) = ctx.globals().set("__apilogueInput", input_json) {
            outcome.error = Some(format!("脚本环境初始化失败：{e}"));
            return;
        }
        ctx.eval::<(), _>(PRELUDE_JS).ok();
        // If the prelude failed to evaluate (should not happen), report it.
        let prelude_ok = ctx
            .eval::<String, _>("typeof pm === 'object' && typeof pm.test === 'function' ? 'ok' : 'missing'")
            .unwrap_or_default()
            == "ok";
        if !prelude_ok {
            outcome.error = Some("脚本沙箱初始化失败（pm API 未定义）".to_string());
            return;
        }

        // Run the user script inside an async wrapper so top-level `await`,
        // promises, timers and async `pm.test` bodies all work. The wrapper's
        // rejection is stored on the collector instead of escaping.
        let wrapped = format!(
            "Promise.resolve().then(async () => {{\n{}\n}}).then(() => {{\n  __apilogueState._completed = true;\n}}, e => {{\n  __apilogueState.error = (e && e.message) ? (String(e.message) + (e.stack ? '\\n' + String(e.stack) : '')) : ((e && e.stack) ? String(e.stack) : String(e));\n  __apilogueState._completed = true;\n}});\n",
            script
        );
        let mut async_error = ctx.eval::<(), _>(wrapped).err().map(|e| format!("{e}"));
        if async_error.is_none() {
            let mut cycles = 0usize;
            loop {
                if timed_out.load(Ordering::SeqCst) {
                    break;
                }
                if let Err(job_err) = ctx.drain_jobs() {
                    if !timed_out.load(Ordering::SeqCst) {
                        async_error = Some(format!("{job_err}"));
                    }
                    break;
                }
                if timed_out.load(Ordering::SeqCst) {
                    break;
                }
                let delay: i64 = ctx.eval("__apilogueNextTimerDelay()").unwrap_or(-1);
                if delay < 0 {
                    break;
                }
                cycles += 1;
                if cycles > 5000 {
                    async_error = Some("脚本产生过多异步任务（已中止）".to_string());
                    break;
                }
                if delay > 0 {
                    let now = Instant::now();
                    if now >= deadline {
                        timed_out.store(true, Ordering::SeqCst);
                        break;
                    }
                    let remaining = deadline.saturating_duration_since(now);
                    let wait = Duration::from_millis(delay as u64).min(remaining);
                    std::thread::sleep(wait);
                    if Instant::now() >= deadline {
                        timed_out.store(true, Ordering::SeqCst);
                        break;
                    }
                }
                if let Err(e) = ctx.eval::<(), _>("__apilogueRunDueTimers()") {
                    async_error = Some(format!("{e}"));
                    break;
                }
            }
        }
        let collected: String = ctx
            .eval::<String, _>("__apilogueCollect()")
            .unwrap_or_else(|_| "{}".to_string());
        if let Ok(raw) = serde_json::from_str::<RawState>(&collected) {
            outcome.tests = raw.tests;
            outcome.logs = raw.logs;
            outcome.mutations = raw.mutations;
            outcome.error = raw.error.filter(|e| !e.trim().is_empty()).or(async_error);
        } else if let Some(err) = async_error {
            outcome.error = Some(err);
        }
    });

    runtime.set_interrupt_handler(None);
    if timed_out.load(Ordering::SeqCst) {
        outcome.error = Some(format!("脚本执行超时（超过 {timeout_ms} ms）"));
    }
    outcome
}

fn native_send_request(
    method: &str,
    url: &str,
    headers_json: &str,
    body: Option<&str>,
) -> String {
    let result: Result<serde_json::Value, String> = (|| {
        let url = url.trim();
        if url.is_empty() {
            return Err("URL 为空".to_string());
        }
        let method_name = method.trim().to_ascii_uppercase();
        let method = reqwest::Method::from_bytes(method_name.as_bytes())
            .map_err(|e| format!("无效的请求方法 `{method_name}`：{e}"))?;
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;
        let mut builder = client.request(method, url);
        if let Ok(lines) = serde_json::from_str::<Vec<String>>(headers_json) {
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    let name = name.trim();
                    if !name.is_empty() {
                        builder = builder.header(name, value.trim());
                    }
                }
            }
        }
        if let Some(body) = body {
            builder = builder.body(body.to_string());
        }
        let started = Instant::now();
        let resp = builder.send().map_err(|e| e.to_string())?;
        let status = resp.status();
        let headers: Vec<Vec<String>> = resp
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                v.to_str()
                    .ok()
                    .map(|s| vec![k.as_str().to_string(), s.to_string()])
            })
            .collect();
        let bytes = resp.bytes().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        Ok(serde_json::json!({
            "code": status.as_u16(),
            "status": status.canonical_reason().unwrap_or(""),
            "headers": headers,
            "body": text,
            "response_time_ms": started.elapsed().as_millis() as u64,
            "response_size": bytes.len(),
        }))
    })();
    match result {
        Ok(value) => value.to_string(),
        Err(err) => serde_json::json!({ "error": err }).to_string(),
    }
}

/* ----------------------------- tests ----------------------------- */

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    fn req() -> ScriptRequest {
        ScriptRequest {
            method: "POST".into(),
            url: "https://api.example.com/v1/users?page=2".into(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some("{\"name\":\"林知夏\"}".into()),
        }
    }

    fn resp() -> ScriptResponse {
        ScriptResponse {
            code: 201,
            status: "Created".into(),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Request-Id".into(), "req_1".into()),
            ],
            body: "{\"id\":\"usr_1\",\"name\":\"林知夏\"}".into(),
            response_time_ms: 128,
            response_size: 46,
        }
    }

    fn vars() -> ScriptVariables {
        ScriptVariables {
            environment: BTreeMap::from([
                ("token".into(), "env-token".into()),
                ("tenant".into(), "acme".into()),
            ]),
            globals: BTreeMap::from([
                ("token".into(), "global-token".into()),
                ("region".into(), "cn".into()),
            ]),
            collection: BTreeMap::new(),
            iteration_data: BTreeMap::new(),
            local: BTreeMap::new(),
        }
    }

    fn run_tests(script: &str) -> ScriptOutcome {
        run_script(
            script,
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &vars(),
            3000,
        )
    }

    #[test]
    fn empty_script_is_noop() {
        let out = run_tests("   \n");
        assert_eq!(out, ScriptOutcome::default());
    }

    #[test]
    fn pm_test_records_pass_and_fail_with_errors() {
        let out = run_tests(
            r#"
            pm.test("status is 201", () => { pm.expect(pm.response.code).to.equal(201); });
            pm.test("fails on purpose", () => { pm.expect(pm.response.code).to.equal(200); });
            pm.test("chained assertions", () => {
                pm.expect([1, 2, 3]).to.include(2).and.lengthOf(3);
                pm.expect({ a: { b: 1 } }).to.have.property("a").and.deep.eql({ b: 1 });
                pm.expect("hello world").to.match(/^hello/).and.include("world");
                pm.expect(5).to.be.above(3).and.below(10).and.not.equal(6);
                pm.expect(true).to.be.true;
                pm.expect(null).to.be.null;
                pm.expect([1, 2]).to.be.an("array").that.is.not.empty;
            });
            "#,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 3);
        assert!(out.tests[0].passed);
        assert!(!out.tests[1].passed);
        assert!(out.tests[1].error.as_deref().unwrap().contains("等于"));
        assert!(out.tests[2].passed, "chained failed: {:?}", out.tests[2].error);
    }

    #[test]
    fn console_captures_all_levels_and_objects() {
        let out = run_tests(
            r#"
            console.log("hello", 42, { a: 1 });
            console.info("info");
            console.warn("warn");
            console.error("err");
            "#,
        );
        assert_eq!(out.logs.len(), 4);
        assert_eq!(out.logs[0].level, "log");
        assert_eq!(out.logs[0].message, "hello 42 {\"a\":1}");
        assert_eq!(out.logs[1].level, "info");
        assert_eq!(out.logs[2].level, "warn");
        assert_eq!(out.logs[3].level, "error");
    }

    #[test]
    fn environment_and_globals_mutations_are_collected() {
        let out = run_tests(
            r#"
            pm.test("vars", () => {
                pm.expect(pm.environment.get("token")).to.equal("env-token");
                pm.expect(pm.globals.get("region")).to.equal("cn");
                pm.expect(pm.variables.get("token")).to.equal("env-token");
                pm.expect(pm.variables.replaceIn("Bearer {{token}} @ {{missing}}")).to.equal("Bearer env-token @ {{missing}}");
            });
            pm.environment.set("token", "new-token");
            pm.environment.set("fresh", "1");
            pm.environment.unset("tenant");
            pm.globals.set("region", "us");
            pm.variables.set("local_only", "x");
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert_eq!(
            out.mutations,
            vec![
                VariableMutation { scope: "environment".into(), key: "token".into(), value: Some("new-token".into()) },
                VariableMutation { scope: "environment".into(), key: "fresh".into(), value: Some("1".into()) },
                VariableMutation { scope: "environment".into(), key: "tenant".into(), value: None },
                VariableMutation { scope: "globals".into(), key: "region".into(), value: Some("us".into()) },
                VariableMutation { scope: "variables".into(), key: "local_only".into(), value: Some("x".into()) },
            ]
        );
    }

    #[test]
    fn iteration_data_is_exposed_and_overrides_environment_in_variables() {
        let mut vars_with_data = vars();
        vars_with_data.iteration_data.insert("token".into(), "data-token".into());
        vars_with_data.iteration_data.insert("email".into(), "row@example.com".into());
        let out = run_script(
            r#"
            pm.test("iteration data", () => {
                pm.expect(pm.iterationData.get("email")).to.equal("row@example.com");
                pm.expect(pm.iterationData.has("email")).to.be.true;
                pm.expect(pm.iterationData.get("missing")).to.be.undefined;
                pm.expect(pm.variables.get("token")).to.equal("data-token");
                pm.expect(pm.variables.get("tenant")).to.equal("acme");
                pm.expect(pm.variables.replaceIn("{{email}} / {{token}}")).to.equal("row@example.com / data-token");
            });
            pm.variables.set("token", "local-token");
            pm.test("local beats data", () => {
                pm.expect(pm.variables.get("token")).to.equal("local-token");
            });
            "#,
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &vars_with_data,
            3000,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert!(out.tests[1].passed, "{:?}", out.tests[1].error);
    }

    #[test]
    fn pm_response_exposes_fields_headers_and_json() {
        let out = run_tests(
            r#"
            pm.test("response fields", () => {
                pm.expect(pm.response.code).to.equal(201);
                pm.expect(pm.response.status).to.equal("Created");
                pm.expect(pm.response.responseTime).to.equal(128);
                pm.expect(pm.response.responseSize).to.equal(46);
                pm.expect(pm.response.headers.get("content-type")).to.include("application/json");
                pm.expect(pm.response.headers.has("X-Request-Id")).to.be.true;
                pm.expect(pm.response.text()).to.include("林知夏");
                pm.expect(pm.response.json()).to.have.property("id", "usr_1");
                pm.response.to.have.status(201);
                pm.response.to.be.ok;
                pm.response.to.have.header("Content-Type");
            });
            pm.test("status chain fails", () => { pm.response.to.have.status(200); });
            pm.test("json chain fails on missing header", () => { pm.response.to.have.header("X-Missing"); });
            "#,
        );
        assert_eq!(out.tests.len(), 3);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert!(!out.tests[1].passed);
        assert!(out.tests[1].error.as_deref().unwrap().contains("201"));
        assert!(!out.tests[2].passed);
    }

    #[test]
    fn pm_request_and_pre_request_phase() {
        let out = run_script(
            r#"
            pm.test("request fields", () => {
                pm.expect(pm.request.method).to.equal("POST");
                pm.expect(pm.request.url.toString()).to.include("users?page=2");
                pm.expect(pm.request.url.raw).to.include("page=2");
                pm.expect(pm.request.headers.get("Content-Type")).to.equal("application/json");
                pm.expect(pm.request.body).to.include("林知夏");
                pm.expect(pm.response).to.be.undefined;
            });
            pm.environment.set("from_pre", pm.request.method);
            "#,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert_eq!(out.mutations.len(), 1);
        assert_eq!(out.mutations[0].value.as_deref(), Some("POST"));
    }

    #[test]
    fn uncaught_errors_and_syntax_errors_are_reported() {
        let out = run_tests("pm.test('before', () => {});\nthrow new Error('boom');");
        assert!(
            out.error.as_deref().unwrap_or("").contains("boom"),
            "error was {:?}",
            out.error
        );
        assert_eq!(out.tests.len(), 1);
        assert!(out.tests[0].passed);

        let syntax = run_tests("function ( {");
        let err = syntax.error.unwrap();
        assert!(!err.is_empty());
    }

    #[test]
    fn execution_timeout_interrupts_infinite_loop() {
        let started = Instant::now();
        let out = run_script(
            "while (true) {}",
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &vars(),
            150,
        );
        assert!(
            out.error.as_deref().unwrap_or("").contains("超时"),
            "expected timeout error, got {:?}",
            out.error
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn done_callback_tests_must_call_done_synchronously() {
        let out = run_tests(
            r#"
            pm.test("done pass", (done) => { pm.expect(1).to.equal(1); done(); });
            pm.test("done error", (done) => { done(new Error("bad")); });
            pm.test("done never called", (done) => {});
            "#,
        );
        assert_eq!(out.tests.len(), 3);
        assert!(out.tests[0].passed);
        assert!(!out.tests[1].passed);
        assert!(out.tests[1].error.as_deref().unwrap().contains("bad"));
        assert!(!out.tests[2].passed);
        assert!(out.tests[2].error.as_deref().unwrap().contains("done"));
    }

    #[test]
    fn async_await_settimeout_and_async_tests_work() {
        let started = Instant::now();
        let out = run_tests(
            r#"
            const order = [];
            async function work() {
                await new Promise((resolve) => setTimeout(() => {
                    order.push("timer");
                    resolve();
                }, 25));
                order.push("after-await");
                return 42;
            }
            setTimeout(() => {
                pm.test("done called asynchronously", (done) => {
                    setTimeout(() => {
                        pm.expect(pm.response.code).to.equal(201);
                        done();
                    }, 10);
                });
            }, 5);
            const value = await work();
            pm.test("async test resolves", async () => {
                pm.expect(value).to.equal(42);
                pm.expect(order).to.eql(["timer", "after-await"]);
            });
            "#,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 2, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "test {} failed: {:?}", test.name, test.error);
        }
        let elapsed = started.elapsed();
        assert!(elapsed >= Duration::from_millis(25), "elapsed {elapsed:?}");
        assert!(elapsed < Duration::from_secs(2), "elapsed {elapsed:?}");
    }

    #[test]
    fn async_test_failures_and_unsettled_promises_are_reported() {
        let out = run_tests(
            r#"
            pm.test("async failure", async () => {
                await new Promise((r) => setTimeout(r, 5));
                pm.expect(1).to.equal(2);
            });
            pm.test("done error async", (done) => {
                setTimeout(() => done(new Error("async boom")), 5);
            });
            pm.test("pending promise", async () => {
                await new Promise(() => {});
            });
            "#,
        );
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        assert!(!out.tests[0].passed);
        assert!(out.tests[0].error.as_deref().unwrap().contains("等于"));
        assert!(!out.tests[1].passed);
        assert!(out.tests[1].error.as_deref().unwrap().contains("async boom"));
        // A pending test promise never settles; the script itself completes
        // because the test was not awaited at top level.
        assert!(!out.tests[2].passed);
        assert!(out.tests[2].error.as_deref().unwrap().contains("未完成"));
    }

    #[test]
    fn top_level_unsettled_await_reports_incomplete_script() {
        let out = run_tests("await new Promise(() => {});");
        assert!(
            out.error.as_deref().unwrap_or("").contains("未完成"),
            "error was {:?}",
            out.error
        );
    }

    #[test]
    fn promise_send_request_resolves_and_rejects() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = "{\"ok\":true}";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        });
        let script = format!(
            r#"
            const res = await pm.sendRequest("http://{addr}/async-aux");
            pm.test("awaited sendRequest", () => {{
                pm.expect(res.code).to.equal(200);
                pm.expect(res.json().ok).to.be.true;
            }});
            let rejected = false;
            try {{
                await pm.sendRequest("http://127.0.0.1:1/refused");
            }} catch (e) {{
                rejected = true;
            }}
            pm.test("rejected sendRequest caught", () => {{
                pm.expect(rejected).to.be.true;
            }});
            "#,
            addr = addr
        );
        let out = run_tests(&script);
        let _ = handle.join();
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert!(out.tests[1].passed, "{:?}", out.tests[1].error);
    }

    #[test]
    fn pm_send_request_calls_local_http_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = "{\"ok\":true,\"echo\":\"secondary\"}";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-Aux: 1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
            request
        });
        let script = format!(
            r#"
            pm.sendRequest("http://{addr}/aux", (err, res) => {{
                pm.test("sendRequest ok", () => {{
                    pm.expect(err).to.be.null;
                    pm.expect(res.code).to.equal(200);
                    pm.expect(res.headers.get("X-Aux")).to.equal("1");
                    pm.expect(res.json().echo).to.equal("secondary");
                }});
            }});
            "#,
            addr = addr
        );
        let out = run_tests(&script);
        let seen = handle.join().unwrap();
        assert!(seen.starts_with("GET /aux"), "unexpected request: {seen}");
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
    }
}
