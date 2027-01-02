//! JavaScript sandbox for Apilogue Pre-request / Tests scripts (SCR-03/04/06/07/10/14).
//!
//! Each call spins up a fresh QuickJS runtime, injects `pm`, `console` and a
//! Chai-like `expect` (implemented in `prelude.js`), executes the user script
//! with an execution deadline, and collects test results, console logs and
//! environment/global variable mutations back into Rust.

use base64::Engine as _;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use flate2::Compression;
use hmac::{Hmac, Mac};
use md5::Md5;
use ripemd::Ripemd160;
use rquickjs::{Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};
use sha3::{
    Keccak224, Keccak256, Keccak384, Keccak512, Sha3_224, Sha3_256, Sha3_384, Sha3_512,
};
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod debug_script;
pub use debug_script::{instrument_script, InstrumentedScript};

mod pac;
pub use pac::evaluate_pac_script;

mod crypto_cipher;

use crypto_cipher::{native_cipher, random_hex};
const PRELUDE_JS: &str = include_str!("prelude.js");

/// Blank lines prepended to the user script wrapper so stack frames coming
/// from the user script have line numbers above every prelude line (SCR-12).
/// Keep in sync with `USER_SCRIPT_LINE_OFFSET` in `prelude.js` (padding + 2).
pub const SCRIPT_LINE_PADDING: usize = 50_000;

fn normalize_script_error_lines(error: String) -> String {
    let mut out = String::with_capacity(error.len());
    let mut rest = error.as_str();
    while let Some(idx) = rest.find("eval_script:") {
        out.push_str(&rest[..idx + "eval_script:".len()]);
        rest = &rest[idx + "eval_script:".len()..];
        let digits_end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if digits_end > 0 {
            if let Ok(line) = rest[..digits_end].parse::<usize>() {
                if line > SCRIPT_LINE_PADDING + 1 {
                    out.push_str(&(line - SCRIPT_LINE_PADDING - 2).to_string());
                } else {
                    out.push_str(&rest[..digits_end]);
                }
            } else {
                out.push_str(&rest[..digits_end]);
            }
        }
        rest = &rest[digits_end..];
    }
    out.push_str(rest);
    out
}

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
    /// True for `pm.test.skip(name)` entries (SCR-12).
    #[serde(default)]
    pub skipped: bool,
    /// 1-based line in the user script where a failed assertion / throw
    /// happened, when it can be derived from the QuickJS stack (SCR-12).
    #[serde(default)]
    pub line: Option<u32>,
}

/// A variable mutation requested by a script; `value == None` means unset.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariableMutation {
    /// `environment` | `globals` | `collection` | `variables`
    pub scope: String,
    pub key: String,
    pub value: Option<String>,
}

/// Flow-control directive set by `pm.execution.setNextRequest` / legacy
/// `postman.setNextRequest` (SCR-09 / RUN-05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NextRequestDirective {
    /// Jump to the request with this name or id (trimmed, must not be empty).
    Name(String),
    /// `setNextRequest(null)` — stop the collection run.
    Stop,
}

/// Runtime options for `pm.sendRequest` (SCR-19).
#[derive(Clone, Debug, Default)]
pub struct ScriptOptions {
    /// Cookie Jar snapshot. When `Some`, `pm.sendRequest` merges matching
    /// cookies into the request (manual `Cookie` names win) and stores each
    /// response's `Set-Cookie` headers back into the jar.
    pub cookie_jar: Option<Vec<apilogue_core::Cookie>>,
    /// Per-request timeout for `pm.sendRequest` in milliseconds (`0` → 30 s).
    pub send_request_timeout_ms: u64,
    /// QuickJS heap limit in bytes (`0` = unlimited; SCR-16).
    pub memory_limit_bytes: usize,
}

/// SCR-20: one variable shown in the script debugger.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugVariable {
    pub scope: String,
    pub name: String,
    pub value: String,
}

/// SCR-20: emitted when execution pauses at an instrumented line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugPause {
    pub line: u32,
    pub variables: Vec<DebugVariable>,
}

/// SCR-20: result of evaluating a debugger expression while paused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugEvalResult {
    pub id: u64,
    pub expression: String,
    pub ok: bool,
    pub value: String,
}

/// SCR-20: control commands sent by the UI while a debug run is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DebugCommand {
    Continue,
    Step,
    Pause,
    Stop,
    Evaluate { id: u64, expression: String },
}

/// SCR-20: options / channels for a debug run. The script runs on a worker
/// thread; `events` delivers pauses, `eval_events` delivers expression
/// evaluation results, and `commands` resumes / steps / stops / evaluates.
pub struct DebugOptions {
    pub breakpoints: Vec<u32>,
    /// Optional per-line JavaScript condition expressions (truthy = pause).
    pub conditions: BTreeMap<u32, String>,
    pub stop_on_entry: bool,
    pub commands: Receiver<DebugCommand>,
    pub events: Sender<DebugPause>,
    pub eval_events: Sender<DebugEvalResult>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptOutcome {
    pub tests: Vec<TestResult>,
    pub logs: Vec<ConsoleEntry>,
    pub mutations: Vec<VariableMutation>,
    /// Uncaught script error / timeout message.
    pub error: Option<String>,
    /// Resulting Cookie Jar when [`ScriptOptions::cookie_jar`] was provided
    /// (SCR-19); includes cookies set / deleted by `pm.sendRequest`.
    pub cookie_jar: Option<Vec<apilogue_core::Cookie>>,
    /// Last flow directive set by `pm.execution.setNextRequest` /
    /// `postman.setNextRequest` (SCR-09 / RUN-05); `None` when not called.
    pub next_request: Option<NextRequestDirective>,
    /// Whether `pm.execution.skipRequest()` was called (SCR-09); honored by
    /// the collection runner's pre-request phase only.
    pub skip_request: bool,
    /// SCR-20: true when the user stopped the debug run with `DebugCommand::Stop`.
    pub debug_stopped: bool,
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
    #[serde(default)]
    next_request_set: bool,
    #[serde(default)]
    next_request: Option<String>,
    #[serde(default)]
    skip_request: bool,
}

/// SCR-20: shared state for a debug run; the native pause hook blocks the
/// script worker thread while the UI inspects variables / sends commands.
struct DebugRuntime {
    breakpoints: HashSet<u32>,
    conditions: BTreeMap<u32, String>,
    stop_on_entry: bool,
    first_hook: AtomicBool,
    step_mode: AtomicBool,
    stop_requested: AtomicBool,
    pause_requested: AtomicBool,
    pause_accumulated_ms: AtomicU64,
    commands: Mutex<Receiver<DebugCommand>>,
    events: Sender<DebugPause>,
    eval_events: Sender<DebugEvalResult>,
}

impl DebugRuntime {
    fn new(options: DebugOptions) -> Self {
        Self {
            breakpoints: options.breakpoints.into_iter().collect(),
            conditions: options.conditions,
            stop_on_entry: options.stop_on_entry,
            first_hook: AtomicBool::new(true),
            step_mode: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            pause_requested: AtomicBool::new(false),
            pause_accumulated_ms: AtomicU64::new(0),
            commands: Mutex::new(options.commands),
            events: options.events,
            eval_events: options.eval_events,
        }
    }

    fn drain_commands(&self) {
        let rx = match self.commands.lock() {
            Ok(rx) => rx,
            Err(poison) => poison.into_inner(),
        };
        loop {
            match rx.try_recv() {
                Ok(DebugCommand::Continue) => {
                    self.step_mode.store(false, Ordering::SeqCst);
                    self.pause_requested.store(false, Ordering::SeqCst);
                }
                Ok(DebugCommand::Step) => {
                    self.step_mode.store(true, Ordering::SeqCst);
                    self.pause_requested.store(false, Ordering::SeqCst);
                }
                Ok(DebugCommand::Pause) => {
                    self.pause_requested.store(true, Ordering::SeqCst);
                }
                Ok(DebugCommand::Stop) => {
                    self.stop_requested.store(true, Ordering::SeqCst);
                }
                Ok(DebugCommand::Evaluate { .. }) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.stop_requested.store(true, Ordering::SeqCst);
                    break;
                }
            }
        }
    }

    /// Called from JS before an instrumented line. Returns `"ok"`, `"stop"` or
    /// a JSON eval request for the JS hook loop.
    fn hit_command(&self, line: u32, variables_json: &str) -> String {
        self.drain_commands();
        if self.stop_requested.load(Ordering::SeqCst) {
            return "stop".to_string();
        }
        let first = self.first_hook.swap(false, Ordering::SeqCst);
        let breakpoint = self.breakpoints.contains(&line);
        let pause_requested = self.pause_requested.swap(false, Ordering::SeqCst);
        let step = self.step_mode.swap(false, Ordering::SeqCst);
        let should_pause =
            breakpoint || pause_requested || step || (self.stop_on_entry && first);
        if !should_pause {
            return "ok".to_string();
        }
        let variables: Vec<DebugVariable> =
            serde_json::from_str(variables_json).unwrap_or_default();
        let _ = self.events.send(DebugPause { line, variables });
        self.wait_for_command()
    }

    /// Called from JS after evaluating an expression while paused; waits for
    /// the next debugger command without emitting another pause event.
    fn resume_command(&self) -> String {
        self.wait_for_command()
    }

    fn wait_for_command(&self) -> String {
        let paused_at = Instant::now();
        let decision = loop {
            let candidate = {
                let rx = match self.commands.lock() {
                    Ok(rx) => rx,
                    Err(poison) => poison.into_inner(),
                };
                let mut found = None;
                loop {
                    match rx.try_recv() {
                        Ok(DebugCommand::Pause) => continue,
                        Ok(cmd) => {
                            found = Some(cmd);
                            break;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            found = Some(DebugCommand::Stop);
                            break;
                        }
                    }
                }
                found
            };
            if let Some(decision) = candidate {
                break decision;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let paused_ms = paused_at.elapsed().as_millis() as u64;
        self.pause_accumulated_ms
            .fetch_add(paused_ms, Ordering::SeqCst);
        match decision {
            DebugCommand::Step => {
                self.step_mode.store(true, Ordering::SeqCst);
                "ok".to_string()
            }
            DebugCommand::Stop => {
                self.stop_requested.store(true, Ordering::SeqCst);
                "stop".to_string()
            }
            DebugCommand::Continue => {
                self.step_mode.store(false, Ordering::SeqCst);
                "ok".to_string()
            }
            DebugCommand::Evaluate { id, expression } => {
                serde_json::json!({
                    "eval": true,
                    "id": id,
                    "expr": expression,
                })
                .to_string()
            }
            DebugCommand::Pause => "ok".to_string(),
        }
    }
}

/// Execute a pre-request or test script with default options (no Cookie Jar,
/// 30 s `pm.sendRequest` timeout). Never panics; failures are reported in
/// [`ScriptOutcome::error`].
pub fn run_script(
    script: &str,
    phase: ScriptPhase,
    request: &ScriptRequest,
    response: Option<&ScriptResponse>,
    vars: &ScriptVariables,
    timeout_ms: u64,
) -> ScriptOutcome {
    run_script_with_options(
        script,
        phase,
        request,
        response,
        vars,
        timeout_ms,
        &ScriptOptions::default(),
    )
}

/// Execute a script with SCR-19 options: `pm.sendRequest` reuses the Cookie
/// Jar and respects the configured request timeout.
pub fn run_script_with_options(
    script: &str,
    phase: ScriptPhase,
    request: &ScriptRequest,
    response: Option<&ScriptResponse>,
    vars: &ScriptVariables,
    timeout_ms: u64,
    options: &ScriptOptions,
) -> ScriptOutcome {
    run_script_internal(
        script,
        phase,
        request,
        response,
        vars,
        timeout_ms,
        options,
        None,
    )
}

/// SCR-20: execute a script with breakpoints / stepping / variable inspection.
/// The caller should run this on a worker thread and poll `events` while
/// sending `commands`; paused time is not counted against `timeout_ms`.
pub fn run_script_with_debug(
    script: &str,
    phase: ScriptPhase,
    request: &ScriptRequest,
    response: Option<&ScriptResponse>,
    vars: &ScriptVariables,
    timeout_ms: u64,
    options: &ScriptOptions,
    debug: DebugOptions,
) -> ScriptOutcome {
    run_script_internal(
        script,
        phase,
        request,
        response,
        vars,
        timeout_ms,
        options,
        Some(debug),
    )
}

fn run_script_internal(
    script: &str,
    phase: ScriptPhase,
    request: &ScriptRequest,
    response: Option<&ScriptResponse>,
    vars: &ScriptVariables,
    timeout_ms: u64,
    options: &ScriptOptions,
    debug: Option<DebugOptions>,
) -> ScriptOutcome {
    let mut outcome = ScriptOutcome {
        cookie_jar: options.cookie_jar.clone(),
        ..Default::default()
    };
    if script.trim().is_empty() {
        return outcome;
    }
    let (script_source, debug_runtime) = match debug {
        Some(debug_options) => (
            instrument_script(script).source,
            Some(Arc::new(DebugRuntime::new(debug_options))),
        ),
        None => (script.to_string(), None),
    };
    let timeout_ms = timeout_ms.max(50);
    let timed_out = Arc::new(AtomicBool::new(false));
    let jar = options
        .cookie_jar
        .as_ref()
        .map(|cookies| Arc::new(Mutex::new(cookies.clone())));
    let jar_for_native = jar.clone();
    let send_timeout_ms = if options.send_request_timeout_ms == 0 {
        30_000
    } else {
        options.send_request_timeout_ms.max(50)
    };

    let runtime = match Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            outcome.error = Some(format!("无法初始化脚本运行时：{e}"));
            return outcome;
        }
    };
    if options.memory_limit_bytes > 0 {
        runtime.set_memory_limit(options.memory_limit_bytes);
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let flag = timed_out.clone();
    let debug_for_interrupt = debug_runtime.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let paused_ms = debug_for_interrupt
            .as_ref()
            .map(|debug| debug.pause_accumulated_ms.load(Ordering::SeqCst))
            .unwrap_or(0);
        if Instant::now() >= deadline + Duration::from_millis(paused_ms) {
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
            move |method: String, url: String, headers_json: String, body: Option<String>| -> String {
                let mut jar_guard = jar_for_native.as_ref().map(|shared| {
                    shared.lock().unwrap_or_else(|poison| poison.into_inner())
                });
                native_send_request(
                    &method,
                    &url,
                    &headers_json,
                    body.as_deref(),
                    jar_guard.as_deref_mut(),
                    send_timeout_ms,
                )
            },
        ) {
            let _ = ctx.globals().set("__apilogueSendRequest", func);
        }
        if let Ok(func) = Function::new(
            ctx.clone(),
            |algo: String, text: String, key: Option<String>, base64_out: bool| -> String {
                native_hash(&algo, &text, key.as_deref(), base64_out)
            },
        ) {
            let _ = ctx.globals().set("__apilogueHash", func);
        }
        if let Ok(func) = Function::new(
            ctx.clone(),
            |algo: String,
             data_hex: String,
             key_hex: Option<String>,
             base64_out: bool|
             -> String {
                native_hash_hex(&algo, &data_hex, key_hex.as_deref(), base64_out)
            },
        ) {
            let _ = ctx.globals().set("__apilogueHashBytes", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |request: String| -> String {
            native_cipher(&request)
        }) {
            let _ = ctx.globals().set("__apilogueCipher", func);
        }
        if let Ok(func) = Function::new(
            ctx.clone(),
            |algo: String,
             password_hex: String,
             salt_hex: String,
             iterations: u32,
             key_len: usize|
             -> String {
                native_pbkdf2(&algo, &password_hex, &salt_hex, iterations, key_len)
            },
        ) {
            let _ = ctx.globals().set("__apiloguePbkdf2", func);
        }
        if let Ok(func) = Function::new(
            ctx.clone(),
            |algo: String,
             password_hex: String,
             salt_hex: String,
             iterations: u32,
             key_len: usize|
             -> String {
                native_evp_kdf(&algo, &password_hex, &salt_hex, iterations, key_len)
            },
        ) {
            let _ = ctx.globals().set("__apilogueEvpKdf", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |len: usize| -> String { random_hex(len) }) {
            let _ = ctx.globals().set("__apilogueRandomHex", func);
        }
        if let Ok(func) = Function::new(
            ctx.clone(),
            |operation: String, data_hex: String, level: i64| -> String {
                native_zlib(&operation, &data_hex, level)
            },
        ) {
            let _ = ctx.globals().set("__apilogueZlib", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |request: String| -> String {
            native_brotli(&request)
        }) {
            let _ = ctx.globals().set("__apilogueBrotli", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |request: String| -> String {
            native_x509(&request)
        }) {
            let _ = ctx.globals().set("__apilogueX509", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |request: String| -> String {
            native_asym(&request)
        }) {
            let _ = ctx.globals().set("__apilogueAsym", func);
        }
        if let Ok(func) = Function::new(ctx.clone(), |request: String| -> String {
            native_aes_gcm(&request)
        }) {
            let _ = ctx.globals().set("__apilogueAesGcm", func);
        }
        if let Some(debug) = debug_runtime.clone() {
            let runtime_for_hook = debug.clone();
            if let Ok(func) = Function::new(
                ctx.clone(),
                move |line: usize, variables_json: String| -> String {
                    let line = line.min(u32::MAX as usize) as u32;
                    runtime_for_hook.hit_command(line, &variables_json)
                },
            ) {
                let _ = ctx.globals().set("__apilogueDebugPause", func);
            }
            let runtime_for_resume = debug.clone();
            if let Ok(func) = Function::new(
                ctx.clone(),
                move |_line: usize, _variables_json: String| -> String {
                    runtime_for_resume.resume_command()
                },
            ) {
                let _ = ctx.globals().set("__apilogueDebugResume", func);
            }
            let eval_tx = debug.eval_events.clone();
            if let Ok(func) = Function::new(
                ctx.clone(),
                move |id: usize, expression: String, ok: bool, value: String| {
                    let _ = eval_tx.send(DebugEvalResult {
                        id: id as u64,
                        expression,
                        ok,
                        value,
                    });
                },
            ) {
                let _ = ctx.globals().set("__apilogueDebugEvalResult", func);
            }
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
        if let Err(e) = ctx
            .globals()
            .set("__apilogueHostInfo", node_host_info().to_string())
        {
            outcome.error = Some(format!("脚本环境初始化失败：{e}"));
            return;
        }
        let conditions_json = debug_runtime
            .as_ref()
            .map(|debug| {
                serde_json::to_string(&debug.conditions).unwrap_or_else(|_| "{}".to_string())
            })
            .unwrap_or_else(|| "{}".to_string());
        let _ = ctx
            .globals()
            .set("__apilogueDebugConditionsJson", conditions_json);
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
            "{}\nPromise.resolve().then(async () => {{\n{}\n}}).then(() => {{\n  __apilogueState._completed = true;\n}}, e => {{\n  __apilogueState.error = (e && e.message) ? (String(e.message) + (e.stack ? '\\n' + String(e.stack) : '')) : ((e && e.stack) ? String(e.stack) : String(e));\n  __apilogueState._completed = true;\n}});\n",
            "\n".repeat(SCRIPT_LINE_PADDING),
            script_source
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
            outcome.error = raw
                .error
                .filter(|e| !e.trim().is_empty())
                .map(normalize_script_error_lines)
                .or(async_error.map(normalize_script_error_lines));
            if raw.next_request_set {
                outcome.next_request = Some(match raw.next_request {
                    Some(name) if !name.trim().is_empty() => {
                        NextRequestDirective::Name(name.trim().to_string())
                    }
                    _ => NextRequestDirective::Stop,
                });
            }
            outcome.skip_request = raw.skip_request;
        } else if let Some(err) = async_error {
            outcome.error = Some(normalize_script_error_lines(err));
        }
    });

    runtime.set_interrupt_handler(None);
    if timed_out.load(Ordering::SeqCst) {
        outcome.error = Some(format!("脚本执行超时（超过 {timeout_ms} ms）"));
    }
    if debug_runtime
        .as_ref()
        .is_some_and(|debug| debug.stop_requested.load(Ordering::SeqCst))
    {
        outcome.debug_stopped = true;
        outcome.error = None;
    }
    if let Some(shared) = &jar {
        outcome.cookie_jar = Some(
            shared
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .clone(),
        );
    }
    outcome
}

/// Digest / HMAC helper exposed to `require('crypto-js')` shims.
/// Maximum decompressed size produced by the `zlib` compatibility module.
const ZLIB_MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;

fn zlib_hex_to_bytes(hex: &str) -> Result<Vec<u8>, String> {
    let bytes = hex.trim().as_bytes();
    if bytes.len() % 2 != 0 {
        return Err("zlib 输入 Hex 长度无效".into());
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let hi = (bytes[index] as char)
            .to_digit(16)
            .ok_or_else(|| "zlib 输入 Hex 含非法字符".to_string())?;
        let lo = (bytes[index + 1] as char)
            .to_digit(16)
            .ok_or_else(|| "zlib 输入 Hex 含非法字符".to_string())?;
        out.push(((hi << 4) | lo) as u8);
        index += 2;
    }
    Ok(out)
}

fn zlib_bytes_to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn zlib_read_limited<R: Read>(mut reader: R, label: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 8192];
    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|err| format!("zlib {label}失败：{err}"))?;
        if count == 0 {
            break;
        }
        if out.len() + count > ZLIB_MAX_OUTPUT_BYTES {
            return Err(format!(
                "zlib 解压输出超过 {} MB 上限",
                ZLIB_MAX_OUTPUT_BYTES / (1024 * 1024)
            ));
        }
        out.extend_from_slice(&buffer[..count]);
    }
    Ok(out)
}

fn native_zlib(operation: &str, data_hex: &str, level: i64) -> String {
    let result = (|| -> Result<Vec<u8>, String> {
        let data = zlib_hex_to_bytes(data_hex)?;
        let compression_level = if level < 0 { 6 } else { level };
        if compression_level > 9 {
            return Err("zlib level 必须在 -1 到 9 之间".into());
        }
        let compression = Compression::new(compression_level as u32);
        let compress = |kind: &str| -> Result<Vec<u8>, String> {
            match kind {
                "gzip" => {
                    let mut encoder = GzEncoder::new(Vec::new(), compression);
                    encoder
                        .write_all(&data)
                        .and_then(|_| encoder.finish())
                        .map_err(|err| format!("zlib 压缩失败：{err}"))
                }
                "deflate" => {
                    let mut encoder = ZlibEncoder::new(Vec::new(), compression);
                    encoder
                        .write_all(&data)
                        .and_then(|_| encoder.finish())
                        .map_err(|err| format!("zlib 压缩失败：{err}"))
                }
                "deflateRaw" => {
                    let mut encoder = DeflateEncoder::new(Vec::new(), compression);
                    encoder
                        .write_all(&data)
                        .and_then(|_| encoder.finish())
                        .map_err(|err| format!("zlib 压缩失败：{err}"))
                }
                other => Err(format!("zlib 不支持的压缩操作：{other}")),
            }
        };
        match operation {
            "gzip" | "deflate" | "deflateRaw" => compress(operation),
            "gunzip" => zlib_read_limited(GzDecoder::new(data.as_slice()), "解压"),
            "inflate" => zlib_read_limited(ZlibDecoder::new(data.as_slice()), "解压"),
            "inflateRaw" => zlib_read_limited(DeflateDecoder::new(data.as_slice()), "解压"),
            "unzip" => {
                if data.starts_with(&[0x1f, 0x8b]) {
                    zlib_read_limited(GzDecoder::new(data.as_slice()), "解压")
                } else {
                    zlib_read_limited(ZlibDecoder::new(data.as_slice()), "解压")
                }
            }
            other => Err(format!("zlib 不支持的操作：{other}")),
        }
    })();
    match result {
        Ok(bytes) => serde_json::json!({ "ok": true, "hex": zlib_bytes_to_hex(&bytes) }).to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

fn native_brotli(request_json: &str) -> String {
    #[derive(Deserialize)]
    struct BrotliRequest {
        op: String,
        data_hex: String,
        #[serde(default)]
        quality: i64,
        #[serde(default)]
        lgwin: i64,
        #[serde(default)]
        mode: i64,
    }
    let result = (|| -> Result<Vec<u8>, String> {
        let request: BrotliRequest = serde_json::from_str(request_json)
            .map_err(|err| format!("brotli 参数无效：{err}"))?;
        let data = zlib_hex_to_bytes(&request.data_hex)
            .map_err(|err| err.replace("zlib", "brotli"))?;
        match request.op.as_str() {
            "compress" => {
                use brotli::enc::backward_references::BrotliEncoderMode;
                let quality = if request.quality < 0 {
                    11
                } else {
                    request.quality
                };
                if quality > 11 {
                    return Err("brotli quality 必须在 0 到 11 之间".into());
                }
                let lgwin = if request.lgwin <= 0 { 22 } else { request.lgwin };
                if !(10..=24).contains(&lgwin) {
                    return Err("brotli lgwin 必须在 10 到 24 之间".into());
                }
                let mode = match request.mode {
                    0 => BrotliEncoderMode::BROTLI_MODE_GENERIC,
                    1 => BrotliEncoderMode::BROTLI_MODE_TEXT,
                    2 => BrotliEncoderMode::BROTLI_MODE_FONT,
                    other => return Err(format!("brotli mode 非法：{other}")),
                };
                let mut params = brotli::enc::BrotliEncoderParams::default();
                params.quality = quality as i32;
                params.lgwin = lgwin as i32;
                params.mode = mode;
                let mut input = data.as_slice();
                let mut out = Vec::new();
                brotli::enc::BrotliCompress(&mut input, &mut out, &params)
                    .map_err(|err| format!("brotli 压缩失败：{err}"))?;
                Ok(out)
            }
            "decompress" => zlib_read_limited(
                brotli::Decompressor::new(data.as_slice(), 4096),
                "解压",
            ),
            other => Err(format!("brotli 不支持的操作：{other}")),
        }
    })();
    match result {
        Ok(bytes) => serde_json::json!({ "ok": true, "hex": zlib_bytes_to_hex(&bytes) }).to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

fn x509_colon_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            out.push(':');
        }
        let _ = write!(&mut out, "{byte:02X}");
    }
    out
}

fn x509_ip_string(bytes: &[u8]) -> String {
    match bytes.len() {
        4 => format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]),
        16 => {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(bytes);
            std::net::Ipv6Addr::from(octets).to_string()
        }
        _ => x509_colon_hex(bytes),
    }
}

fn x509_attribute_name(oid: &x509_parser::der_parser::oid::Oid<'_>) -> String {
    let raw = oid.to_id_string();
    match raw.as_str() {
        "2.5.4.3" => "CN".to_string(),
        "2.5.4.6" => "C".to_string(),
        "2.5.4.7" => "L".to_string(),
        "2.5.4.8" => "ST".to_string(),
        "2.5.4.10" => "O".to_string(),
        "2.5.4.11" => "OU".to_string(),
        "2.5.4.5" => "serialNumber".to_string(),
        "2.5.4.9" => "street".to_string(),
        "2.5.4.12" => "title".to_string(),
        "2.5.4.13" => "description".to_string(),
        "2.5.4.15" => "businessCategory".to_string(),
        "2.5.4.17" => "postalCode".to_string(),
        "1.2.840.113549.1.9.1" => "emailAddress".to_string(),
        "0.9.2342.19200300.100.1.25" => "DC".to_string(),
        _ => raw,
    }
}

fn x509_name_string(name: &x509_parser::x509::X509Name<'_>) -> String {
    let mut lines = Vec::new();
    for rdn in name.iter() {
        let mut parts = Vec::new();
        for attr in rdn.iter() {
            let value = attr
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|_| String::from_utf8_lossy(attr.as_slice()).to_string());
            parts.push(format!("{}={}", x509_attribute_name(attr.attr_type()), value));
        }
        lines.push(parts.join(" + "));
    }
    lines.join("\n")
}

fn native_x509(request_json: &str) -> String {
    #[derive(Deserialize)]
    struct X509Request {
        data_hex: String,
    }
    let result = (|| -> Result<serde_json::Value, String> {
        use x509_parser::extensions::{GeneralName, ParsedExtension};
        use x509_parser::pem::parse_x509_pem;
        use x509_parser::parse_x509_certificate;

        let request: X509Request = serde_json::from_str(request_json)
            .map_err(|err| format!("X509 参数无效：{err}"))?;
        let data = zlib_hex_to_bytes(&request.data_hex)
            .map_err(|err| err.replace("zlib", "X509"))?;
        let der_owned;
        let der: &[u8] = if data.starts_with(b"-----BEGIN") {
            let (_, pem) = parse_x509_pem(&data)
                .map_err(|err| format!("X509 PEM 解析失败：{err:?}"))?;
            if pem.label != "CERTIFICATE" {
                return Err(format!(
                    "X509 PEM 标签不是 CERTIFICATE：{}",
                    pem.label
                ));
            }
            der_owned = pem.contents;
            der_owned.as_slice()
        } else {
            data.as_slice()
        };
        let (_, cert) = parse_x509_certificate(der)
            .map_err(|err| format!("X509 DER 解析失败：{err}"))?;
        let raw = cert.as_raw();
        let subject = x509_name_string(cert.subject());
        let issuer = x509_name_string(cert.issuer());
        let mut subject_cn = Vec::new();
        for cn in cert.subject().iter_common_name() {
            if let Ok(value) = cn.as_str() {
                subject_cn.push(value.to_string());
            }
        }
        let not_before = cert.validity().not_before.to_datetime();
        let not_after = cert.validity().not_after.to_datetime();
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let format_time = |month: u8, day: u8, hour: u8, minute: u8, second: u8, year: i32| {
            let name = MONTHS
                .get(month.saturating_sub(1) as usize)
                .copied()
                .unwrap_or("Jan");
            format!("{name} {day:>2} {hour:02}:{minute:02}:{second:02} {year} GMT")
        };
        let valid_from = format_time(
            not_before.month() as u8,
            not_before.day(),
            not_before.hour(),
            not_before.minute(),
            not_before.second(),
            not_before.year(),
        );
        let valid_to = format_time(
            not_after.month() as u8,
            not_after.day(),
            not_after.hour(),
            not_after.minute(),
            not_after.second(),
            not_after.year(),
        );
        let serial_bytes = cert.raw_serial();
        let mut serial_hex = String::new();
        for byte in serial_bytes {
            use std::fmt::Write as _;
            let _ = write!(&mut serial_hex, "{byte:02X}");
        }
        let fingerprint = x509_colon_hex(&<Sha1 as Digest>::digest(raw));
        let fingerprint256 = x509_colon_hex(&<Sha256 as Digest>::digest(raw));
        let fingerprint512 = x509_colon_hex(&<Sha512 as Digest>::digest(raw));

        let mut san_dns = Vec::new();
        let mut san_ip = Vec::new();
        let mut san_email = Vec::new();
        let mut san_uri = Vec::new();
        let mut san_display = Vec::new();
        let mut key_usage = Vec::new();
        let mut ca = false;
        let mut info_access = Vec::new();
        for extension in cert.extensions() {
            match extension.parsed_extension() {
                ParsedExtension::SubjectAlternativeName(san) => {
                    for name in &san.general_names {
                        match name {
                            GeneralName::DNSName(value) => {
                                san_dns.push(value.to_string());
                                san_display.push(format!("DNS:{value}"));
                            }
                            GeneralName::RFC822Name(value) => {
                                san_email.push(value.to_string());
                                san_display.push(format!("email:{value}"));
                            }
                            GeneralName::URI(value) => {
                                san_uri.push(value.to_string());
                                san_display.push(format!("URI:{value}"));
                            }
                            GeneralName::IPAddress(bytes) => {
                                let ip = x509_ip_string(bytes);
                                san_display.push(format!("IP Address:{ip}"));
                                san_ip.push(ip);
                            }
                            GeneralName::RegisteredID(oid) => {
                                san_display.push(format!("Registered ID:{}", oid.to_id_string()));
                            }
                            GeneralName::DirectoryName(name) => {
                                san_display.push(format!("DirName:{}", x509_name_string(name)));
                            }
                            _ => {}
                        }
                    }
                }
                ParsedExtension::KeyUsage(usage) => {
                    let mut push = |enabled: bool, name: &str| {
                        if enabled {
                            key_usage.push(name.to_string());
                        }
                    };
                    push(usage.digital_signature(), "Digital Signature");
                    push(usage.non_repudiation(), "Non Repudiation");
                    push(usage.key_encipherment(), "Key Encipherment");
                    push(usage.data_encipherment(), "Data Encipherment");
                    push(usage.key_agreement(), "Key Agreement");
                    push(usage.key_cert_sign(), "Key Cert Sign");
                    push(usage.crl_sign(), "CRL Sign");
                    push(usage.encipher_only(), "Encipher Only");
                    push(usage.decipher_only(), "Decipher Only");
                }
                ParsedExtension::BasicConstraints(constraints) => {
                    ca = constraints.ca;
                }
                ParsedExtension::AuthorityInfoAccess(aia) => {
                    for desc in aia.iter() {
                        let method = match desc.access_method.to_id_string().as_str() {
                            "1.3.6.1.5.5.7.48.1" => "OCSP".to_string(),
                            "1.3.6.1.5.5.7.48.2" => "CA Issuers".to_string(),
                            other => other.to_string(),
                        };
                        let location = match &desc.access_location {
                            GeneralName::URI(uri) => format!("URI:{uri}"),
                            GeneralName::DNSName(dns) => format!("DNS:{dns}"),
                            GeneralName::IPAddress(bytes) => {
                                format!("IP Address:{}", x509_ip_string(bytes))
                            }
                            _ => String::new(),
                        };
                        if !location.is_empty() {
                            info_access.push(format!("{method} - {location}"));
                        }
                    }
                }
                _ => {}
            }
        }

        let public_key_oid = cert.public_key().algorithm.algorithm.to_id_string();
        let public_key_type = match public_key_oid.as_str() {
            "1.2.840.113549.1.1.1" => "rsa",
            "1.2.840.10045.2.1" => "ec",
            "1.3.101.112" => "ed25519",
            "1.3.101.113" => "ed448",
            "1.2.840.10040.4.1" => "dsa",
            _ => "unknown",
        };
        let named_curve = cert
            .public_key()
            .algorithm
            .parameters
            .as_ref()
            .and_then(|params| params.as_oid().ok())
            .map(|oid| match oid.to_id_string().as_str() {
                "1.2.840.10045.3.1.7" => "prime256v1".to_string(),
                "1.3.132.0.34" => "secp384r1".to_string(),
                "1.3.132.0.35" => "secp521r1".to_string(),
                other => other.to_string(),
            });

        Ok(serde_json::json!({
            "ok": true,
            "raw_hex": zlib_bytes_to_hex(raw),
            "subject": subject,
            "subject_cn": subject_cn,
            "issuer": issuer,
            "valid_from": valid_from,
            "valid_to": valid_to,
            "valid_from_ms": not_before.unix_timestamp() * 1000,
            "valid_to_ms": not_after.unix_timestamp() * 1000,
            "serial_number": serial_hex,
            "fingerprint": fingerprint,
            "fingerprint256": fingerprint256,
            "fingerprint512": fingerprint512,
            "subject_alt_name": if san_display.is_empty() {
                None
            } else {
                Some(san_display.join(", "))
            },
            "san_dns": san_dns,
            "san_ip": san_ip,
            "san_email": san_email,
            "san_uri": san_uri,
            "key_usage": key_usage,
            "ca": ca,
            "info_access": info_access.join("\n"),
            "public_key_type": public_key_type,
            "named_curve": named_curve,
            "public_key_hex": zlib_bytes_to_hex(cert.public_key().raw),
        }))
    })();
    match result {
        Ok(value) => value.to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

const ED25519_SPKI_PREFIX: &[u8] = &[
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];
const EC_P256_SPKI_PREFIX: &[u8] = &[
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
    0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];
const EC_P384_SPKI_PREFIX: &[u8] = &[
    0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05,
    0x2b, 0x81, 0x04, 0x00, 0x22, 0x03, 0x62, 0x00,
];

struct AsymPrivateInfo {
    key_type: &'static str,
    named_curve: Option<&'static str>,
    public_spki: Vec<u8>,
}

struct AsymPublicInfo {
    key_type: &'static str,
    named_curve: Option<&'static str>,
    raw: Vec<u8>,
}

fn asym_parse_private(der: &[u8]) -> Result<AsymPrivateInfo, String> {
    use ring::rand::SystemRandom;
    use ring::signature;
    if let Ok(key_pair) = signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(der) {
        let mut spki = ED25519_SPKI_PREFIX.to_vec();
        spki.extend_from_slice(key_pair.public_key().as_ref());
        return Ok(AsymPrivateInfo {
            key_type: "ed25519",
            named_curve: None,
            public_spki: spki,
        });
    }
    let rng = SystemRandom::new();
    use ring::signature::KeyPair as _;
    if let Ok(key_pair) =
        signature::EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_ASN1_SIGNING, der, &rng)
    {
        let mut spki = EC_P256_SPKI_PREFIX.to_vec();
        spki.extend_from_slice(key_pair.public_key().as_ref());
        return Ok(AsymPrivateInfo {
            key_type: "ec",
            named_curve: Some("prime256v1"),
            public_spki: spki,
        });
    }
    if let Ok(key_pair) =
        signature::EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P384_SHA384_ASN1_SIGNING, der, &rng)
    {
        let mut spki = EC_P384_SPKI_PREFIX.to_vec();
        spki.extend_from_slice(key_pair.public_key().as_ref());
        return Ok(AsymPrivateInfo {
            key_type: "ec",
            named_curve: Some("secp384r1"),
            public_spki: spki,
        });
    }
    Err("不支持的私钥格式（仅支持 Ed25519 / EC P-256 / P-384 的 PKCS#8）".into())
}

fn asym_parse_public(der: &[u8]) -> Result<AsymPublicInfo, String> {
    use x509_parser::prelude::{FromDer, SubjectPublicKeyInfo};
    let (_, spki) = <SubjectPublicKeyInfo as FromDer<'_, x509_parser::error::X509Error>>::from_der(
        der,
    )
    .map_err(|err| format!("公钥 SPKI 解析失败：{err:?}"))?;
    let algorithm = spki.algorithm.algorithm.to_id_string();
    let raw = spki.subject_public_key.data.as_ref().to_vec();
    match algorithm.as_str() {
        "1.3.101.112" => {
            if raw.len() != 32 {
                return Err("Ed25519 公钥长度无效".into());
            }
            Ok(AsymPublicInfo {
                key_type: "ed25519",
                named_curve: None,
                raw,
            })
        }
        "1.2.840.10045.2.1" => {
            let curve = spki
                .algorithm
                .parameters
                .as_ref()
                .and_then(|params| params.as_oid().ok())
                .map(|oid| oid.to_id_string())
                .unwrap_or_default();
            let (named_curve, expected_len) = match curve.as_str() {
                "1.2.840.10045.3.1.7" => ("prime256v1", 65usize),
                "1.3.132.0.34" => ("secp384r1", 97usize),
                other => {
                    return Err(format!(
                        "不支持的 EC 曲线 OID：{other:?}（仅支持 P-256 / P-384）"
                    ))
                }
            };
            if raw.len() != expected_len {
                return Err(format!(
                    "EC 公钥长度无效（{named_curve} 期望 {expected_len} 字节）"
                ));
            }
            Ok(AsymPublicInfo {
                key_type: "ec",
                named_curve: Some(named_curve),
                raw,
            })
        }
        other => Err(format!(
            "不支持的密钥算法 OID：{other}（仅支持 Ed25519 / EC P-256 / P-384）"
        )),
    }
}

fn native_asym(request_json: &str) -> String {
    #[derive(Deserialize)]
    struct AsymRequest {
        op: String,
        #[serde(default)]
        kind: String,
        #[serde(default)]
        curve: String,
        #[serde(default)]
        key_hex: String,
        #[serde(default)]
        data_hex: String,
        #[serde(default)]
        signature_hex: String,
        #[serde(default)]
        public_hex: String,
        #[serde(default)]
        cert_hex: String,
    }
    let result = (|| -> Result<serde_json::Value, String> {
        use ring::rand::SystemRandom;
        use ring::signature;
        use ring::signature::KeyPair as _;
        let request: AsymRequest = serde_json::from_str(request_json)
            .map_err(|err| format!("非对称密钥参数无效：{err}"))?;
        match request.op.as_str() {
            "generate" => {
                let rng = SystemRandom::new();
                match request.kind.as_str() {
                    "ed25519" => {
                        let document = signature::Ed25519KeyPair::generate_pkcs8(&rng)
                            .map_err(|_| "Ed25519 密钥生成失败".to_string())?;
                        let key_pair = signature::Ed25519KeyPair::from_pkcs8(document.as_ref())
                            .map_err(|_| "Ed25519 密钥解析失败".to_string())?;
                        let mut spki = ED25519_SPKI_PREFIX.to_vec();
                        spki.extend_from_slice(key_pair.public_key().as_ref());
                        Ok(serde_json::json!({
                            "ok": true,
                            "private_pkcs8_hex": zlib_bytes_to_hex(document.as_ref()),
                            "public_spki_hex": zlib_bytes_to_hex(&spki),
                            "key_type": "ed25519",
                            "named_curve": null,
                        }))
                    }
                    "ec" => {
                        let (algorithm, prefix, named_curve) = match request.curve.as_str() {
                            "p256" => (
                                &signature::ECDSA_P256_SHA256_ASN1_SIGNING,
                                EC_P256_SPKI_PREFIX,
                                "prime256v1",
                            ),
                            "p384" => (
                                &signature::ECDSA_P384_SHA384_ASN1_SIGNING,
                                EC_P384_SPKI_PREFIX,
                                "secp384r1",
                            ),
                            other => {
                                return Err(format!(
                                    "不支持的 EC 曲线：{other}（仅支持 prime256v1 / secp384r1）"
                                ))
                            }
                        };
                        let document = signature::EcdsaKeyPair::generate_pkcs8(algorithm, &rng)
                            .map_err(|_| "EC 密钥生成失败".to_string())?;
                        let key_pair =
                            signature::EcdsaKeyPair::from_pkcs8(algorithm, document.as_ref(), &rng)
                                .map_err(|_| "EC 密钥解析失败".to_string())?;
                        let mut spki = prefix.to_vec();
                        spki.extend_from_slice(key_pair.public_key().as_ref());
                        Ok(serde_json::json!({
                            "ok": true,
                            "private_pkcs8_hex": zlib_bytes_to_hex(document.as_ref()),
                            "public_spki_hex": zlib_bytes_to_hex(&spki),
                            "key_type": "ec",
                            "named_curve": named_curve,
                        }))
                    }
                    other => Err(format!("不支持的密钥类型：{other}（仅支持 ec / ed25519）")),
                }
            }
            "describe_private" => {
                let der = zlib_hex_to_bytes(&request.key_hex)
                    .map_err(|err| err.replace("zlib", "密钥"))?;
                let info = asym_parse_private(&der)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "key_type": info.key_type,
                    "named_curve": info.named_curve,
                    "public_spki_hex": zlib_bytes_to_hex(&info.public_spki),
                }))
            }
            "describe_public" => {
                let der = zlib_hex_to_bytes(&request.key_hex)
                    .map_err(|err| err.replace("zlib", "密钥"))?;
                let info = asym_parse_public(&der)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "key_type": info.key_type,
                    "named_curve": info.named_curve,
                    "public_spki_hex": zlib_bytes_to_hex(&der),
                }))
            }
            "sign" => {
                let der = zlib_hex_to_bytes(&request.key_hex)
                    .map_err(|err| err.replace("zlib", "私钥"))?;
                let data = zlib_hex_to_bytes(&request.data_hex)
                    .map_err(|err| err.replace("zlib", "签名数据"))?;
                let info = asym_parse_private(&der)?;
                let signature = if info.key_type == "ed25519" {
                    let key_pair = signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(&der)
                        .map_err(|_| "Ed25519 私钥解析失败".to_string())?;
                    key_pair.sign(&data).as_ref().to_vec()
                } else {
                    let rng = SystemRandom::new();
                    let algorithm = match info.named_curve {
                        Some("prime256v1") => &signature::ECDSA_P256_SHA256_ASN1_SIGNING,
                        Some("secp384r1") => &signature::ECDSA_P384_SHA384_ASN1_SIGNING,
                        _ => return Err("不支持的 EC 私钥曲线".into()),
                    };
                    let key_pair = signature::EcdsaKeyPair::from_pkcs8(algorithm, &der, &rng)
                        .map_err(|_| "EC 私钥解析失败".to_string())?;
                    key_pair
                        .sign(&rng, &data)
                        .map_err(|_| "ECDSA 签名失败".to_string())?
                        .as_ref()
                        .to_vec()
                };
                Ok(serde_json::json!({
                    "ok": true,
                    "signature_hex": zlib_bytes_to_hex(&signature),
                    "key_type": info.key_type,
                    "named_curve": info.named_curve,
                }))
            }
            "verify" => {
                let der = zlib_hex_to_bytes(&request.key_hex)
                    .map_err(|err| err.replace("zlib", "公钥"))?;
                let data = zlib_hex_to_bytes(&request.data_hex)
                    .map_err(|err| err.replace("zlib", "验签数据"))?;
                let signature = zlib_hex_to_bytes(&request.signature_hex)
                    .map_err(|err| err.replace("zlib", "签名"))?;
                let info = asym_parse_public(&der)?;
                let valid = if info.key_type == "ed25519" {
                    let public_key =
                        signature::UnparsedPublicKey::new(&signature::ED25519, &info.raw);
                    public_key.verify(&data, &signature).is_ok()
                } else {
                    let algorithm = match info.named_curve {
                        Some("prime256v1") => &signature::ECDSA_P256_SHA256_ASN1,
                        Some("secp384r1") => &signature::ECDSA_P384_SHA384_ASN1,
                        _ => return Err("不支持的 EC 公钥曲线".into()),
                    };
                    let public_key = signature::UnparsedPublicKey::new(algorithm, &info.raw);
                    public_key.verify(&data, &signature).is_ok()
                };
                Ok(serde_json::json!({
                    "ok": true,
                    "valid": valid,
                    "key_type": info.key_type,
                    "named_curve": info.named_curve,
                }))
            }
            "verify_cert" => {
                use x509_parser::prelude::{
                    FromDer, SubjectPublicKeyInfo, X509Error,
                };
                let der = zlib_hex_to_bytes(&request.cert_hex)
                    .map_err(|err| err.replace("zlib", "证书"))?;
                let (_, cert) = x509_parser::parse_x509_certificate(&der)
                    .map_err(|err| format!("X509 证书解析失败：{err}"))?;
                let public_der = if request.public_hex.trim().is_empty() {
                    None
                } else {
                    Some(
                        zlib_hex_to_bytes(&request.public_hex)
                            .map_err(|err| err.replace("zlib", "公钥"))?,
                    )
                };
                let valid = match public_der {
                    Some(bytes) => {
                        let (_, spki) =
                            <SubjectPublicKeyInfo as FromDer<'_, X509Error>>::from_der(&bytes)
                                .map_err(|err| format!("公钥 SPKI 解析失败：{err:?}"))?;
                        cert.verify_signature(Some(&spki)).is_ok()
                    }
                    None => cert.verify_signature(None).is_ok(),
                };
                Ok(serde_json::json!({ "ok": true, "valid": valid }))
            }
            other => Err(format!("非对称密钥不支持的操作：{other}")),
        }
    })();
    match result {
        Ok(value) => value.to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

fn native_aes_gcm(request_json: &str) -> String {
    #[derive(Deserialize)]
    struct GcmRequest {
        op: String,
        bits: u32,
        key_hex: String,
        nonce_hex: String,
        #[serde(default)]
        aad_hex: String,
        data_hex: String,
        #[serde(default)]
        tag_hex: String,
    }
    let result = (|| -> Result<Vec<u8>, String> {
        use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_128_GCM, AES_256_GCM};
        let request: GcmRequest = serde_json::from_str(request_json)
            .map_err(|err| format!("AES-GCM 参数无效：{err}"))?;
        let algorithm = match request.bits {
            128 => &AES_128_GCM,
            256 => &AES_256_GCM,
            other => return Err(format!("不支持的 AES-GCM 密钥长度：{other} 位")),
        };
        let decode = |hex: &str, label: &str| -> Result<Vec<u8>, String> {
            if hex.trim().is_empty() {
                return Ok(Vec::new());
            }
            let bytes = hex.trim().as_bytes();
            if bytes.len() % 2 != 0 {
                return Err(format!("AES-GCM {label} Hex 长度无效"));
            }
            let mut out = Vec::with_capacity(bytes.len() / 2);
            let mut index = 0;
            while index < bytes.len() {
                let hi = (bytes[index] as char)
                    .to_digit(16)
                    .ok_or_else(|| format!("AES-GCM {label} 含非法 Hex 字符"))?;
                let lo = (bytes[index + 1] as char)
                    .to_digit(16)
                    .ok_or_else(|| format!("AES-GCM {label} 含非法 Hex 字符"))?;
                out.push(((hi << 4) | lo) as u8);
                index += 2;
            }
            Ok(out)
        };
        let key = decode(&request.key_hex, "密钥")?;
        let expected_key_len = request.bits as usize / 8;
        if key.len() != expected_key_len {
            return Err(format!(
                "AES-GCM 密钥长度必须为 {expected_key_len} 字节（实际 {} 字节）",
                key.len()
            ));
        }
        let nonce = decode(&request.nonce_hex, "nonce")?;
        if nonce.len() != 12 {
            return Err(format!(
                "AES-GCM nonce 必须为 12 字节（实际 {} 字节）",
                nonce.len()
            ));
        }
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes.copy_from_slice(&nonce);
        let aad = decode(&request.aad_hex, "AAD")?;
        let mut data = decode(&request.data_hex, "数据")?;
        let unbound = UnboundKey::new(algorithm, &key)
            .map_err(|_| "AES-GCM 密钥初始化失败".to_string())?;
        let key_handle = LessSafeKey::new(unbound);
        match request.op.as_str() {
            "encrypt" => {
                key_handle
                    .seal_in_place_append_tag(
                        Nonce::assume_unique_for_key(nonce_bytes),
                        Aad::from(aad.as_slice()),
                        &mut data,
                    )
                    .map_err(|_| "AES-GCM 加密失败".to_string())?;
                Ok(data)
            }
            "decrypt" => {
                let tag = decode(&request.tag_hex, "认证标签")?;
                if tag.len() != 16 {
                    return Err(format!(
                        "AES-GCM 认证标签必须为 16 字节（实际 {} 字节）",
                        tag.len()
                    ));
                }
                data.extend_from_slice(&tag);
                let plain = key_handle
                    .open_in_place(
                        Nonce::assume_unique_for_key(nonce_bytes),
                        Aad::from(aad.as_slice()),
                        &mut data,
                    )
                    .map_err(|_| "GCM 认证失败（数据、AAD 或认证标签无效）".to_string())?;
                Ok(plain.to_vec())
            }
            other => Err(format!("未知 AES-GCM 操作：{other}")),
        }
    })();
    match result {
        Ok(bytes) => serde_json::json!({ "ok": true, "hex": zlib_bytes_to_hex(&bytes) }).to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

/// Host information exposed to the sandbox for the Node `os` compatibility
/// module (platform names follow Node.js conventions).
fn node_host_info() -> serde_json::Value {
    let platform = match std::env::consts::OS {
        "windows" => "win32",
        "macos" => "darwin",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "x86" => "ia32",
        "aarch64" => "arm64",
        other => other,
    };
    let os_type = match std::env::consts::OS {
        "windows" => "Windows_NT",
        "macos" => "Darwin",
        "linux" => "Linux",
        other => other,
    };
    let trim_trailing_sep = |mut path: String| {
        while path.len() > 1 && (path.ends_with('\\') || path.ends_with('/')) {
            path.pop();
        }
        path
    };
    let tmpdir = trim_trailing_sep(std::env::temp_dir().to_string_lossy().to_string());
    let homedir = if cfg!(windows) {
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
    } else {
        std::env::var_os("HOME")
    }
    .map(|value| value.to_string_lossy().to_string())
    .unwrap_or_default();
    let homedir = trim_trailing_sep(homedir);
    let hostname = if cfg!(windows) {
        std::env::var_os("COMPUTERNAME")
    } else {
        std::env::var_os("HOSTNAME")
    }
    .map(|value| value.to_string_lossy().to_string())
    .unwrap_or_default();
    let cwd = std::env::current_dir()
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_default();
    serde_json::json!({
        "platform": platform,
        "arch": arch,
        "type": os_type,
        "eol": if cfg!(windows) { "\r\n" } else { "\n" },
        "endianness": if cfg!(target_endian = "big") { "BE" } else { "LE" },
        "tmpdir": tmpdir,
        "homedir": homedir,
        "hostname": hostname,
        "cwd": cwd,
        "pid": std::process::id(),
    })
}

fn native_hash(algo: &str, text: &str, key: Option<&str>, base64_out: bool) -> String {
    native_hash_bytes(
        algo,
        text.as_bytes(),
        key.unwrap_or("").as_bytes(),
        base64_out,
    )
}

fn native_hash_hex(
    algo: &str,
    data_hex: &str,
    key_hex: Option<&str>,
    base64_out: bool,
) -> String {
    let Some(data) = decode_hex_bytes(data_hex) else {
        return String::new();
    };
    let key = match key_hex {
        Some(hex) => match decode_hex_bytes(hex) {
            Some(bytes) => bytes,
            None => return String::new(),
        },
        None => Vec::new(),
    };
    native_hash_bytes(algo, &data, &key, base64_out)
}

fn native_hash_bytes(algo: &str, data: &[u8], key_bytes: &[u8], base64_out: bool) -> String {
    let digest: Vec<u8> = match algo.to_ascii_lowercase().as_str() {
        "md5" => Md5::digest(data).to_vec(),
        "sha1" => Sha1::digest(data).to_vec(),
        "sha224" => Sha224::digest(data).to_vec(),
        "sha256" => Sha256::digest(data).to_vec(),
        "sha384" => Sha384::digest(data).to_vec(),
        "sha512" => Sha512::digest(data).to_vec(),
        "sha3-224" => Keccak224::digest(data).to_vec(),
        "sha3-256" => Keccak256::digest(data).to_vec(),
        "sha3-384" => Keccak384::digest(data).to_vec(),
        "sha3-512" => Keccak512::digest(data).to_vec(),
        "fips-sha3-224" => Sha3_224::digest(data).to_vec(),
        "fips-sha3-256" => Sha3_256::digest(data).to_vec(),
        "fips-sha3-384" => Sha3_384::digest(data).to_vec(),
        "fips-sha3-512" => Sha3_512::digest(data).to_vec(),
        "ripemd160" | "rmd160" => Ripemd160::digest(data).to_vec(),
        "hmac-md5" => {
            let mut mac = <Hmac<Md5> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        "hmac-sha1" => {
            let mut mac = <Hmac<Sha1> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        "hmac-sha224" => {
            let mut mac = <Hmac<Sha224> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        "hmac-sha256" => {
            let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        "hmac-sha384" => {
            let mut mac = <Hmac<Sha384> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        "hmac-sha512" => {
            let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(key_bytes)
                .expect("HMAC accepts keys of any size");
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        _ => return String::new(),
    };
    if base64_out {
        base64::engine::general_purpose::STANDARD.encode(&digest)
    } else {
        let mut hex = String::with_capacity(digest.len() * 2);
        for byte in digest {
            hex.push_str(&format!("{byte:02x}"));
        }
        hex
    }
}

fn decode_hex_bytes(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index < bytes.len() {
        let hi = (bytes[index] as char).to_digit(16)?;
        let lo = (bytes[index + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        index += 2;
    }
    Some(out)
}

fn encode_hex_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

macro_rules! derive_pbkdf2_hmac {
    ($digest:ty, $password:expr, $salt:expr, $iterations:expr, $key_len:expr) => {{
        let password: &[u8] = $password;
        let salt: &[u8] = $salt;
        let iterations: u32 = $iterations;
        let key_len: usize = $key_len;
        let mut out = Vec::with_capacity(key_len);
        let mut block_index: u32 = 1;
        while out.len() < key_len {
            let mut mac = <Hmac<$digest> as Mac>::new_from_slice(password)
                .expect("HMAC accepts keys of any size");
            mac.update(salt);
            mac.update(&block_index.to_be_bytes());
            let mut u = mac.finalize().into_bytes().to_vec();
            let mut t = u.clone();
            for _ in 1..iterations {
                let mut mac = <Hmac<$digest> as Mac>::new_from_slice(password)
                    .expect("HMAC accepts keys of any size");
                mac.update(&u);
                u = mac.finalize().into_bytes().to_vec();
                for (t_byte, u_byte) in t.iter_mut().zip(u.iter()) {
                    *t_byte ^= *u_byte;
                }
            }
            out.extend_from_slice(&t);
            block_index = block_index.checked_add(1).unwrap_or(1);
        }
        out.truncate(key_len);
        out
    }};
}

fn native_pbkdf2(
    algo: &str,
    password_hex: &str,
    salt_hex: &str,
    iterations: u32,
    key_len: usize,
) -> String {
    if key_len == 0 || key_len > 4096 {
        return String::new();
    }
    let Some(password) = decode_hex_bytes(password_hex) else {
        return String::new();
    };
    let Some(salt) = decode_hex_bytes(salt_hex) else {
        return String::new();
    };
    let iterations = iterations.max(1);
    let out = match algo.trim().to_ascii_lowercase().as_str() {
        "md5" | "hmac-md5" => {
            derive_pbkdf2_hmac!(Md5, &password, &salt, iterations, key_len)
        }
        "sha1" | "hmac-sha1" => {
            derive_pbkdf2_hmac!(Sha1, &password, &salt, iterations, key_len)
        }
        "sha256" | "hmac-sha256" => {
            derive_pbkdf2_hmac!(Sha256, &password, &salt, iterations, key_len)
        }
        "sha512" | "hmac-sha512" => {
            derive_pbkdf2_hmac!(Sha512, &password, &salt, iterations, key_len)
        }
        _ => return String::new(),
    };
    encode_hex_bytes(&out)
}

macro_rules! derive_evp_kdf {
    ($digest:ty, $password:expr, $salt:expr, $iterations:expr, $key_len:expr) => {{
        let password: &[u8] = $password;
        let salt: &[u8] = $salt;
        let iterations: u32 = $iterations;
        let key_len: usize = $key_len;
        let mut out = Vec::with_capacity(key_len);
        let mut prev: Vec<u8> = Vec::new();
        while out.len() < key_len {
            let mut hasher = <$digest>::new();
            if !prev.is_empty() {
                hasher.update(&prev);
            }
            hasher.update(password);
            hasher.update(salt);
            let mut block = hasher.finalize().to_vec();
            for _ in 1..iterations {
                block = <$digest>::digest(&block).to_vec();
            }
            out.extend_from_slice(&block);
            prev = block;
        }
        out.truncate(key_len);
        out
    }};
}

fn native_evp_kdf(
    algo: &str,
    password_hex: &str,
    salt_hex: &str,
    iterations: u32,
    key_len: usize,
) -> String {
    if key_len == 0 || key_len > 4096 {
        return String::new();
    }
    let Some(password) = decode_hex_bytes(password_hex) else {
        return String::new();
    };
    let Some(salt) = decode_hex_bytes(salt_hex) else {
        return String::new();
    };
    let iterations = iterations.max(1);
    let out = match algo.trim().to_ascii_lowercase().as_str() {
        "md5" => derive_evp_kdf!(Md5, &password, &salt, iterations, key_len),
        "sha1" => derive_evp_kdf!(Sha1, &password, &salt, iterations, key_len),
        "sha256" => derive_evp_kdf!(Sha256, &password, &salt, iterations, key_len),
        "sha512" => derive_evp_kdf!(Sha512, &password, &salt, iterations, key_len),
        _ => return String::new(),
    };
    encode_hex_bytes(&out)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Merge matching Cookie Jar entries into `pm.sendRequest` headers (SCR-19).
/// Manual `Cookie` names win; missing jar cookies are appended.
fn apply_jar_to_send_headers(
    headers: &mut Vec<(String, String)>,
    jar: &[apilogue_core::Cookie],
    url: &str,
    now: i64,
) {
    let matched = apilogue_core::cookies_for_url(jar, url, now);
    if matched.is_empty() {
        return;
    }
    let mut existing_names: Vec<String> = Vec::new();
    for (_, value) in headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
    {
        for pair in value.split(';') {
            if let Some((name, _)) = pair.split_once('=') {
                let name = name.trim();
                if !name.is_empty() && !existing_names.iter().any(|known| known == name) {
                    existing_names.push(name.to_string());
                }
            }
        }
    }
    let extras: Vec<apilogue_core::Cookie> = matched
        .into_iter()
        .filter(|cookie| !existing_names.iter().any(|name| name == &cookie.name))
        .collect();
    let Some(joined) = apilogue_core::build_cookie_header(&extras) else {
        return;
    };
    if let Some((_, value)) = headers
        .iter_mut()
        .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
    {
        if value.trim().is_empty() {
            *value = joined;
        } else {
            value.push_str("; ");
            value.push_str(&joined);
        }
    } else {
        headers.push(("Cookie".to_string(), joined));
    }
}

/// Store `Set-Cookie` headers from a `pm.sendRequest` response into the jar.
fn absorb_response_set_cookies(
    jar: &mut Vec<apilogue_core::Cookie>,
    response_url: &str,
    headers: &[(String, String)],
    now: i64,
) {
    let mut changed = false;
    for (name, value) in headers {
        if !name.eq_ignore_ascii_case("set-cookie") {
            continue;
        }
        if let Some(cookie) = apilogue_core::parse_set_cookie(value, response_url, now) {
            if apilogue_core::store_cookie(jar, cookie, now) {
                changed = true;
            }
        }
    }
    if apilogue_core::prune_expired_cookies(jar, now) > 0 {
        changed = true;
    }
    if changed {
        jar.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        const MAX_SCRIPT_COOKIES: usize = 300;
        if jar.len() > MAX_SCRIPT_COOKIES {
            let drop_count = jar.len() - MAX_SCRIPT_COOKIES;
            jar.drain(0..drop_count);
        }
    }
}

fn script_redirect_method(method: &reqwest::Method, status: u16) -> reqwest::Method {
    let get = reqwest::Method::GET;
    match status {
        303 => {
            if method == &reqwest::Method::HEAD {
                method.clone()
            } else {
                get
            }
        }
        301 | 302 => {
            if method == &reqwest::Method::POST {
                get
            } else {
                method.clone()
            }
        }
        _ => method.clone(),
    }
}

/// Refresh the Cookie header for the next redirect hop: jar cookies (including
/// Set-Cookie just absorbed from the previous hop) replace same-name values
/// and fill in missing names, while unrelated manual cookies are preserved.
fn refresh_jar_cookies_after_redirect(
    headers: &mut Vec<(String, String)>,
    jar: &[apilogue_core::Cookie],
    url: &str,
    now: i64,
) {
    let matched = apilogue_core::cookies_for_url(jar, url, now);
    if matched.is_empty() {
        return;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (_, value) in headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
    {
        for part in value.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            match part.split_once('=') {
                Some((name, val)) => {
                    pairs.push((name.trim().to_string(), val.trim().to_string()))
                }
                None => pairs.push((part.to_string(), String::new())),
            }
        }
    }
    for cookie in &matched {
        if let Some(existing) = pairs.iter_mut().find(|(name, _)| name == &cookie.name) {
            existing.1 = cookie.value.clone();
        } else {
            pairs.push((cookie.name.clone(), cookie.value.clone()));
        }
    }
    headers.retain(|(name, _)| !name.eq_ignore_ascii_case("cookie"));
    let joined = pairs
        .into_iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("; ");
    headers.push(("Cookie".to_string(), joined));
}

fn same_script_origin(a: &reqwest::Url, b: &reqwest::Url) -> bool {
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

fn native_send_request(
    method: &str,
    url: &str,
    headers_json: &str,
    body: Option<&str>,
    mut jar: Option<&mut Vec<apilogue_core::Cookie>>,
    timeout_ms: u64,
) -> String {
    let result: Result<serde_json::Value, String> = (|| {
        let url = url.trim();
        if url.is_empty() {
            return Err("URL 为空".to_string());
        }
        // SEC-09: scripts may only send http / https requests (no file:// /
        // data:// / other local schemes), regardless of network settings.
        if let Some(scheme) = apilogue_core::restricted_url_scheme(url) {
            return Err(format!(
                "SEC-09：已拦截危险协议 `{scheme}://`；pm.sendRequest 仅允许 http / https 请求"
            ));
        }
        let method_name = method.trim().to_ascii_uppercase();
        let method = reqwest::Method::from_bytes(method_name.as_bytes())
            .map_err(|e| format!("无效的请求方法 `{method_name}`：{e}"))?;
        let mut request_headers: Vec<(String, String)> = Vec::new();
        if let Ok(lines) = serde_json::from_str::<Vec<String>>(headers_json) {
            for line in lines {
                if let Some((name, value)) = line.split_once(':') {
                    let name = name.trim();
                    if !name.is_empty() {
                        request_headers.push((name.to_string(), value.trim().to_string()));
                    }
                }
            }
        }
        let manage_jar = jar.is_some();
        let mut request_jar: Vec<apilogue_core::Cookie> =
            jar.as_deref().cloned().unwrap_or_default();
        if manage_jar {
            apply_jar_to_send_headers(&mut request_headers, &request_jar, url, now_unix());
        }
        let total_timeout = Duration::from_millis(timeout_ms.max(50));
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(total_timeout)
            .user_agent(concat!("Apilogue/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;
        let started = Instant::now();
        let mut current_url = url.to_string();
        let mut current_method = method.clone();
        let mut current_body: Option<String> = body.map(str::to_string);
        let mut hops = 0usize;
        let (status, response_headers, bytes, final_url) = loop {
            let elapsed = started.elapsed();
            if elapsed >= total_timeout {
                return Err(format!(
                    "在 {} ms 内未完成请求",
                    total_timeout.as_millis()
                ));
            }
            let remaining = total_timeout.saturating_sub(elapsed);
            let mut builder = client
                .request(current_method.clone(), &current_url)
                .timeout(remaining);
            for (name, value) in &request_headers {
                builder = builder.header(name.as_str(), value.as_str());
            }
            if let Some(body) = &current_body {
                builder = builder.body(body.clone());
            }
            let resp = builder.send().map_err(|e| e.to_string())?;
            let status = resp.status();
            let response_headers: Vec<(String, String)> = resp
                .headers()
                .iter()
                .filter_map(|(k, v)| {
                    v.to_str()
                        .ok()
                        .map(|s| (k.as_str().to_string(), s.to_string()))
                })
                .collect();
            let response_url = resp.url().as_str().to_string();
            let location = response_headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("location"))
                .map(|(_, value)| value.clone());
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                if let Some(location) = location {
                    if hops >= 10 {
                        return Err("重定向次数过多（超过 10 次）".to_string());
                    }
                    let base = reqwest::Url::parse(&current_url)
                        .map_err(|e| format!("当前 URL 无法解析：{e}"))?;
                    let target = base
                        .join(&location)
                        .map_err(|e| format!("无效的 Location `{location}`：{e}"))?;
                    if !matches!(target.scheme(), "http" | "https") {
                        return Err(format!(
                            "拒绝重定向到不支持的协议 `{}`（仅允许 http / https）",
                            target.scheme()
                        ));
                    }
                    // Cookies set on this hop apply to the very next request.
                    absorb_response_set_cookies(
                        &mut request_jar,
                        &response_url,
                        &response_headers,
                        now_unix(),
                    );
                    let target_url = target.to_string();
                    let next_method = script_redirect_method(&current_method, status.as_u16());
                    let switched_to_bodyless = matches!(
                        next_method,
                        reqwest::Method::GET | reqwest::Method::HEAD
                    ) && !matches!(
                        current_method,
                        reqwest::Method::GET | reqwest::Method::HEAD
                    );
                    if switched_to_bodyless {
                        current_body = None;
                        request_headers.retain(|(name, _)| {
                            !matches!(
                                name.to_ascii_lowercase().as_str(),
                                "content-length" | "content-type" | "content-encoding"
                            )
                        });
                    }
                    if !same_script_origin(&base, &target) {
                        request_headers.retain(|(name, _)| {
                            !matches!(
                                name.to_ascii_lowercase().as_str(),
                                "authorization"
                                    | "cookie"
                                    | "proxy-authorization"
                                    | "host"
                            )
                        });
                    }
                    current_method = next_method;
                    refresh_jar_cookies_after_redirect(
                        &mut request_headers,
                        &request_jar,
                        &target_url,
                        now_unix(),
                    );
                    current_url = target_url;
                    hops += 1;
                    continue;
                }
            }
            let bytes = resp.bytes().map_err(|e| e.to_string())?;
            break (status, response_headers, bytes, response_url);
        };
        absorb_response_set_cookies(
            &mut request_jar,
            &final_url,
            &response_headers,
            now_unix(),
        );
        if let Some(jar) = jar.as_deref_mut() {
            *jar = request_jar;
        }
        let headers: Vec<Vec<String>> = response_headers
            .into_iter()
            .map(|(name, value)| vec![name, value])
            .collect();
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

/* ----------------------------- script compatibility (SCR-21 / IO-14) ----------------------------- */

/// Built-in `require()` modules supported by the embedded sandbox.
pub const SUPPORTED_REQUIRE_MODULES: &[&str] = &[
    "crypto-js",
    "cryptojs",
    "lodash",
    "moment",
    "uuid",
    "cheerio",
    "xml2js",
    "ajv",
    "tv4",
    "qs",
    "he",
    "chai",
    "csv-parse/lib/sync",
    "csv-parse/sync",
    "csv-parse",
    "buffer",
    "querystring",
    "path",
    "assert",
    "crypto",
    "url",
    "util",
    "events",
    "os",
    "string_decoder",
    "zlib",
    "process",
    "stream",
    "stream/promises",
];

/// Unsupported APIs / methods recognized by the compatibility scanner.
const UNSUPPORTED_SCRIPT_APIS: &[(&str, &str)] = &[
    ("pm.visualizer", "pm.visualizer（暂未兼容）"),
    ("pm.vault", "pm.vault（暂未兼容）"),
    ("pm.execution.runRequest", "pm.execution.runRequest（暂未兼容）"),
];

/// Whether `require(name)` is accepted by the sandbox.
pub fn require_module_supported(name: &str) -> bool {
    let raw = name.trim().to_ascii_lowercase();
    let key = raw.strip_prefix("node:").unwrap_or(&raw);
    matches!(
        key,
        "crypto-js"
            | "cryptojs"
            | "lodash"
            | "lodash/index"
            | "_"
            | "moment"
            | "uuid"
            | "uuid/v4"
            | "cheerio"
            | "xml2js"
            | "ajv"
            | "tv4"
            | "qs"
            | "he"
            | "chai"
            | "csv-parse/lib/sync"
            | "csv-parse/sync"
            | "csv-parse"
            | "buffer"
            | "buffer/"
            | "querystring"
            | "path"
            | "path/posix"
            | "path/win32"
            | "assert"
            | "assert/strict"
            | "crypto"
            | "url"
            | "util"
            | "events"
            | "os"
            | "string_decoder"
            | "zlib"
            | "process"
            | "stream"
            | "stream/promises"
    ) || key.starts_with("lodash/")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequireModuleUsage {
    pub name: String,
    pub supported: bool,
    pub location: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnsupportedScriptApi {
    pub name: String,
    pub location: String,
}

/// Static compatibility report for Postman / Apilogue scripts before import
/// (SCR-21 / IO-14). It inspects `require()` module names and known
/// unsupported sandbox APIs; comments and string contents are ignored for API
/// detection while `require('...')` literals are resolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptCompatibilityReport {
    pub scripts_scanned: usize,
    pub total_chars: usize,
    pub require_modules: Vec<RequireModuleUsage>,
    pub unsupported_apis: Vec<UnsupportedScriptApi>,
    pub warnings: Vec<String>,
}

impl ScriptCompatibilityReport {
    pub fn has_issues(&self) -> bool {
        !self.warnings.is_empty()
    }

    pub fn supported_require_count(&self) -> usize {
        self.require_modules.iter().filter(|m| m.supported).count()
    }

    pub fn unsupported_require_count(&self) -> usize {
        self.require_modules.iter().filter(|m| !m.supported).count()
    }

    pub fn issues_count(&self) -> usize {
        self.unsupported_require_count() + self.unsupported_apis.len()
    }
}

/// Mask out comments and string contents while keeping the exact character
/// length (quotes are kept so `require('...')` arguments can be read from the
/// original source at the same indices).
fn mask_js_source(source: &str) -> Vec<char> {
    let chars: Vec<char> = source.chars().collect();
    let mut out = chars.clone();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            let start = i;
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            for k in start..i {
                out[k] = ' ';
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            let start = i;
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            let end = (i + 2).min(chars.len());
            for k in start..end {
                if out[k] != '\n' {
                    out[k] = ' ';
                }
            }
            i = end;
            continue;
        }
        if c == '"' || c == '\'' || c == '`' {
            let quote = c;
            let mut j = i + 1;
            while j < chars.len() {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    out[j] = ' ';
                    out[j + 1] = ' ';
                    j += 2;
                    continue;
                }
                if chars[j] == quote {
                    break;
                }
                if chars[j] != '\n' {
                    out[j] = ' ';
                }
                j += 1;
            }
            i = if j < chars.len() { j + 1 } else { j };
            continue;
        }
        i += 1;
    }
    out
}

fn is_js_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

fn extract_require_modules(original: &[char], mask: &[char]) -> Vec<String> {
    let needle: Vec<char> = "require".chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= mask.len() {
        if mask[i..].starts_with(&needle)
            && (i == 0 || !is_js_ident_char(mask[i - 1]))
            && (i + needle.len() >= mask.len() || !is_js_ident_char(mask[i + needle.len()]))
        {
            let mut j = i + needle.len();
            while j < mask.len() && mask[j].is_whitespace() {
                j += 1;
            }
            if j < mask.len() && mask[j] == '(' {
                j += 1;
                while j < mask.len() && mask[j].is_whitespace() {
                    j += 1;
                }
                if j < mask.len() && (mask[j] == '\'' || mask[j] == '"' || mask[j] == '`') {
                    let quote = mask[j];
                    let start = j + 1;
                    j += 1;
                    while j < mask.len() {
                        if original[j] == '\\' && j + 1 < mask.len() {
                            j += 2;
                            continue;
                        }
                        if original[j] == quote {
                            break;
                        }
                        j += 1;
                    }
                    if j < mask.len() {
                        let raw: String = original[start..j].iter().collect();
                        if quote != '`' || !raw.contains("${") {
                            let name = raw.trim().to_string();
                            if !name.is_empty() && !out.contains(&name) {
                                out.push(name);
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    out
}

fn contains_api_usage(code: &str, api: &str) -> bool {
    let chars: Vec<char> = code.chars().collect();
    let needle: Vec<char> = api.chars().collect();
    if needle.is_empty() || chars.len() < needle.len() {
        return false;
    }
    for i in 0..=(chars.len() - needle.len()) {
        if chars[i..].starts_with(&needle) {
            let before_ok = i == 0 || !is_js_ident_char(chars[i - 1]);
            let after_ok = i + needle.len() >= chars.len()
                || !is_js_ident_char(chars[i + needle.len()]);
            if before_ok && after_ok {
                return true;
            }
        }
    }
    false
}

/// Analyze scripts for compatibility with the embedded sandbox. Each entry is
/// `(location label, script source)`; empty scripts are skipped.
pub fn analyze_script_compatibility(scripts: &[(&str, &str)]) -> ScriptCompatibilityReport {
    let mut report = ScriptCompatibilityReport::default();
    for (location, source) in scripts {
        if source.trim().is_empty() {
            continue;
        }
        report.scripts_scanned += 1;
        report.total_chars += source.chars().count();
        let original: Vec<char> = source.chars().collect();
        let mask = mask_js_source(source);
        let code: String = mask.iter().collect();
        for module in extract_require_modules(&original, &mask) {
            if report
                .require_modules
                .iter()
                .any(|m| m.name.eq_ignore_ascii_case(&module))
            {
                continue;
            }
            let supported = require_module_supported(&module);
            if !supported {
                report.warnings.push(format!(
                    "脚本「{location}」使用了暂不支持的模块 require('{module}')"
                ));
            }
            report.require_modules.push(RequireModuleUsage {
                name: module,
                supported,
                location: (*location).to_string(),
            });
        }
        for (api, label) in UNSUPPORTED_SCRIPT_APIS {
            if report.unsupported_apis.iter().any(|a| a.name == *api) {
                continue;
            }
            if contains_api_usage(&code, api) {
                report.unsupported_apis.push(UnsupportedScriptApi {
                    name: (*api).to_string(),
                    location: (*location).to_string(),
                });
                report.warnings.push(format!(
                    "脚本「{location}」调用了暂未兼容的 API {label}"
                ));
            }
        }
    }
    report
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
    fn collection_variables_sit_between_environment_and_globals() {
        let mut with_collection = vars();
        with_collection
            .collection
            .insert("token".into(), "collection-token".into());
        with_collection
            .collection
            .insert("tenant".into(), "collection-tenant".into());
        with_collection
            .collection
            .insert("collection_only".into(), "c1".into());
        let out = run_script(
            r#"
            pm.test("collection priority", () => {
                pm.expect(pm.collectionVariables.get("collection_only")).to.equal("c1");
                pm.expect(pm.collectionVariables.get("token")).to.equal("collection-token");
                pm.expect(pm.variables.get("token")).to.equal("env-token");
                pm.expect(pm.variables.get("tenant")).to.equal("acme");
                pm.expect(pm.variables.replaceIn("{{collection_only}}/{{region}}")).to.equal("c1/cn");
            });
            pm.collectionVariables.set("collection_only", "c2");
            pm.collectionVariables.set("fresh", "new");
            pm.collectionVariables.unset("tenant");
            "#,
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &with_collection,
            3000,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert_eq!(
            out.mutations,
            vec![
                VariableMutation {
                    scope: "collection".into(),
                    key: "collection_only".into(),
                    value: Some("c2".into()),
                },
                VariableMutation {
                    scope: "collection".into(),
                    key: "fresh".into(),
                    value: Some("new".into()),
                },
                VariableMutation {
                    scope: "collection".into(),
                    key: "tenant".into(),
                    value: None,
                },
            ]
        );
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
    fn builtin_btoa_atob_and_uuid_modules_work() {
        let out = run_tests(
            r#"
            const uuid = require("uuid");
            const uuidV4 = require("uuid/v4");
            pm.test("btoa/atob", () => {
                pm.expect(btoa("hello")).to.equal("aGVsbG8=");
                pm.expect(atob("aGVsbG8=")).to.equal("hello");
                pm.expect(btoa("\u00ff")).to.equal("/w==");
                let threw = false;
                try { btoa("\u4e2d"); } catch (e) { threw = /Latin1/.test(String(e.message)); }
                pm.expect(threw).to.be.true;
            });
            pm.test("uuid", () => {
                const id = uuid.v4();
                pm.expect(id).to.match(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
                pm.expect(uuid.validate(id)).to.be.true;
                pm.expect(uuid.version(id)).to.equal(4);
                pm.expect(uuid.validate("not-a-uuid")).to.be.false;
                pm.expect(uuid.validate(uuidV4())).to.be.true;
                pm.expect(uuid.v4()).to.not.equal(uuid.v4());
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2, "tests={:?} logs={:?}", out.tests, out.logs);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert!(out.tests[1].passed, "{:?}", out.tests[1].error);
    }

    #[test]
    fn crypto_js_digest_hmac_and_encoders_match_known_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("digests and hmac", () => {
                pm.expect(CryptoJS.MD5("abc").toString()).to.equal("900150983cd24fb0d6963f7d28e17f72");
                pm.expect(CryptoJS.SHA1("abc").toString()).to.equal("a9993e364706816aba3e25717850c26c9cd0d89d");
                pm.expect(CryptoJS.SHA256("abc").toString()).to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(CryptoJS.SHA256("abc").toString(CryptoJS.enc.Hex)).to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(CryptoJS.SHA256("abc").toString(CryptoJS.enc.Base64)).to.equal("ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=");
                pm.expect(CryptoJS.enc.Hex.stringify(CryptoJS.SHA256("abc"))).to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(CryptoJS.HmacSHA256("The quick brown fox jumps over the lazy dog", "key").toString()).to.equal("f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
                pm.expect(CryptoJS.HmacSHA1("The quick brown fox jumps over the lazy dog", "key").toString()).to.equal("de7c9b85b8b78aa6bc8a7a36f70a90701c9db4d9");
            });
            pm.test("encoders", () => {
                pm.expect(CryptoJS.enc.Base64.stringify(CryptoJS.enc.Utf8.parse("hello"))).to.equal("aGVsbG8=");
                pm.expect(CryptoJS.enc.Hex.stringify(CryptoJS.enc.Utf8.parse("abc"))).to.equal("616263");
                pm.expect(CryptoJS.lib.WordArray.create([0x00010203, 0x04050607], 6).toString()).to.equal("000102030405");
                pm.expect(CryptoJS.enc.Hex.parse("deadbeef").toString(CryptoJS.enc.Base64)).to.equal("3q2+7w==");
            });
            pm.test("AES passphrase roundtrip", () => {
                const encrypted = CryptoJS.AES.encrypt("你好 Apilogue", "secret");
                const base64 = encrypted.toString();
                pm.expect(base64.startsWith("U2FsdGVkX1")).to.be.true;
                pm.expect(CryptoJS.AES.decrypt(base64, "secret").toString(CryptoJS.enc.Utf8)).to.equal("你好 Apilogue");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_encodings_and_kdf_match_known_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("Latin1 and UTF-16 encoders", () => {
                pm.expect(CryptoJS.enc.Latin1.parse("café").toString()).to.equal("636166e9");
                pm.expect(CryptoJS.enc.Hex.parse("636166e9").toString(CryptoJS.enc.Latin1)).to.equal("café");
                pm.expect(CryptoJS.enc.Latin1.stringify(CryptoJS.enc.Utf8.parse("café"))).to.equal("cafÃ©");
                pm.expect(CryptoJS.enc.Utf16.parse("AB").toString()).to.equal("00410042");
                pm.expect(CryptoJS.enc.Utf16BE.parse("AB").toString()).to.equal("00410042");
                pm.expect(CryptoJS.enc.Utf16LE.parse("AB").toString()).to.equal("41004200");
                pm.expect(CryptoJS.enc.Utf16LE.parse("你").toString()).to.equal("604f");
                pm.expect(CryptoJS.enc.Utf16BE.stringify(CryptoJS.enc.Utf16BE.parse("你好"))).to.equal("你好");
                pm.expect(CryptoJS.enc.Utf16LE.stringify(CryptoJS.enc.Utf16LE.parse("你好"))).to.equal("你好");
            });
            pm.test("PBKDF2 SHA1 and SHA256 vectors", () => {
                pm.expect(CryptoJS.PBKDF2("password", "salt", {
                    keySize: 5, iterations: 1, hasher: CryptoJS.algo.SHA1
                }).toString()).to.equal("0c60c80f961f0e71f3a9b524af6012062fe037a6");
                pm.expect(CryptoJS.PBKDF2("password", "salt", {
                    keySize: 5, iterations: 2, hasher: CryptoJS.algo.SHA1
                }).toString()).to.equal("ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
                pm.expect(CryptoJS.PBKDF2("password", "salt", {
                    keySize: 8, iterations: 1, hasher: CryptoJS.algo.SHA256
                }).toString()).to.equal("120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
                pm.expect(CryptoJS.PBKDF2("password", "salt", {
                    keySize: 5, iterations: 1
                }).toString()).to.equal("0c60c80f961f0e71f3a9b524af6012062fe037a6");
                pm.expect(CryptoJS.PBKDF2(CryptoJS.enc.Hex.parse("70617373776f7264"), "salt", {
                    keySize: 5, iterations: 1, hasher: CryptoJS.SHA1
                }).toString()).to.equal("0c60c80f961f0e71f3a9b524af6012062fe037a6");
            });
            pm.test("EvpKDF MD5 default", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                pm.expect(CryptoJS.EvpKDF("secret", salt, { keySize: 4 }).toString()).to.equal("6c634f48357975117b982645f825e6e6");
                pm.expect(CryptoJS.EvpKDF("secret", salt, { keySize: 4, iterations: 2 }).toString()).to.not.equal("6c634f48357975117b982645f825e6e6");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_rc4_matches_known_vectors_and_handles_drop() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("RC4 known vectors", () => {
                const key = CryptoJS.enc.Latin1.parse("Key");
                const encrypted = CryptoJS.RC4.encrypt(CryptoJS.enc.Latin1.parse("Plaintext"), key);
                pm.expect(encrypted.toString(CryptoJS.enc.Hex)).to.equal("bbf316e8d940af0ad3");
                pm.expect(CryptoJS.RC4.decrypt(encrypted, key).toString(CryptoJS.enc.Latin1)).to.equal("Plaintext");
                const wikiKey = CryptoJS.enc.Latin1.parse("Wiki");
                const wiki = CryptoJS.RC4.encrypt("pedia", wikiKey);
                pm.expect(wiki.toString(CryptoJS.enc.Hex)).to.equal("1021bf0420");
                pm.expect(CryptoJS.RC4.decrypt(wiki, wikiKey).toString(CryptoJS.enc.Utf8)).to.equal("pedia");
            });
            pm.test("RC4 passphrase and RC4Drop", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                const encrypted = CryptoJS.RC4.encrypt("hello rc4", "secret", { salt });
                const base64 = encrypted.toString();
                pm.expect(base64.startsWith("U2FsdGVkX1")).to.be.true;
                pm.expect(CryptoJS.RC4.decrypt(base64, "secret").toString(CryptoJS.enc.Utf8)).to.equal("hello rc4");

                const key = CryptoJS.enc.Latin1.parse("Key");
                const dropped = CryptoJS.RC4Drop.encrypt("Plaintext", key);
                pm.expect(dropped.toString(CryptoJS.enc.Hex)).to.not.equal("bbf316e8d940af0ad3");
                pm.expect(CryptoJS.RC4Drop.decrypt(dropped, key).toString(CryptoJS.enc.Latin1)).to.equal("Plaintext");

                const one = CryptoJS.RC4Drop.encrypt("Plaintext", key, { drop: 1 });
                pm.expect(CryptoJS.RC4Drop.decrypt(one, key, { drop: 1 }).toString(CryptoJS.enc.Latin1)).to.equal("Plaintext");
                pm.expect(CryptoJS.RC4Drop.decrypt(one, key, { drop: 2 }).toString(CryptoJS.enc.Latin1)).to.not.equal("Plaintext");
                const passDropped = CryptoJS.RC4Drop.encrypt("drop-pass", "secret", { salt, drop: 8 });
                pm.expect(CryptoJS.RC4Drop.decrypt(passDropped, "secret", { drop: 8 }).toString(CryptoJS.enc.Utf8)).to.equal("drop-pass");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_rabbit_and_rabbitlegacy_match_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("Rabbit vectors", () => {
                const zeroKey = CryptoJS.enc.Hex.parse("00".repeat(16));
                const zeros = CryptoJS.enc.Hex.parse("00".repeat(16));
                const cases = [
                    [zeroKey, undefined, "02f74a1c26456bf5ecd6a536f05457b1"],
                    [CryptoJS.enc.Hex.parse("c21fcf3881cd5ee8628accb0a9890df8"), undefined, "3d02e0c730559112b473b790dee018df"],
                    [CryptoJS.enc.Hex.parse("1d272c6a2d8e3dfcac14056b78d633a0"), undefined, "a3a97abb80393820b7e50c4abb53823d"],
                    [CryptoJS.enc.Hex.parse("0053a6f94c9ff24598eb3e91e4378add"), CryptoJS.enc.Hex.parse("0d74db42a91077de"), "75d186d6bc6905c64f1b2dfdd51f7bfc"],
                    [CryptoJS.enc.Hex.parse("0558abfe51a4f74a9df04396e93c8fe2"), CryptoJS.enc.Hex.parse("167de44bb21980e7"), "476e2750c73856c93563b5f546f56a6a"],
                    [CryptoJS.enc.Hex.parse("0a5db00356a9fc4fa2f5489bee4194e7"), CryptoJS.enc.Hex.parse("1f86ed54bb2289f0"), "921fcf4983891365a7dc901924b5e24b"],
                ];
                for (const [key, iv, expected] of cases) {
                    const cfg = iv ? { iv } : undefined;
                    pm.expect(CryptoJS.Rabbit.encrypt(zeros, key, cfg).ciphertext.toString())
                        .to.equal(expected);
                }
            });
            pm.test("RabbitLegacy vectors", () => {
                const zeroKey = CryptoJS.enc.Hex.parse("00".repeat(16));
                const zeros = CryptoJS.enc.Hex.parse("00".repeat(16));
                const cases = [
                    [zeroKey, undefined, "02f74a1c26456bf5ecd6a536f05457b1"],
                    [CryptoJS.enc.Hex.parse("dc51c3ac3bfc62f12e3d36fe91281329"), undefined, "9c51e28784c37fe9a127f63ec8f32d3d"],
                    [CryptoJS.enc.Hex.parse("c09b0043e9e9ab0187e0c73383957415"), undefined, "9b60d002fd5ceb32accd41a0cd0db10c"],
                    [zeroKey, CryptoJS.enc.Hex.parse("0000000000000000"), "edb70567375dcd7cd89554f85e27a7c6"],
                    [zeroKey, CryptoJS.enc.Hex.parse("597e26c175f573c3"), "6d7d012292ccdce0e2120058b94ecd1f"],
                    [zeroKey, CryptoJS.enc.Hex.parse("2717f4d21a56eba6"), "4d1051a123afb670bf8d8505c8d85a44"],
                ];
                for (const [key, iv, expected] of cases) {
                    const cfg = iv ? { iv } : undefined;
                    pm.expect(CryptoJS.RabbitLegacy.encrypt(zeros, key, cfg).ciphertext.toString())
                        .to.equal(expected);
                }
            });
            pm.test("Rabbit roundtrip", () => {
                const key = CryptoJS.enc.Hex.parse("0123456789abcdeffedcba9876543210");
                const iv = CryptoJS.enc.Hex.parse("0011223344556677");
                for (const cipher of [CryptoJS.Rabbit, CryptoJS.RabbitLegacy]) {
                    const encrypted = cipher.encrypt("hello rabbit", key, { iv });
                    pm.expect(cipher.decrypt(encrypted, key, { iv }).toString(CryptoJS.enc.Utf8))
                        .to.equal("hello rabbit");
                }
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                for (const cipher of [CryptoJS.Rabbit, CryptoJS.RabbitLegacy]) {
                    const pass = cipher.encrypt("pass rabbit", "secret", { salt });
                    pm.expect(pass.toString().startsWith("U2FsdGVkX1")).to.be.true;
                    pm.expect(cipher.decrypt(pass, "secret").toString(CryptoJS.enc.Utf8))
                        .to.equal("pass rabbit");
                }
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_streaming_cipher_interfaces_match_one_shot() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("Rabbit multipart process emits keystream chunks progressively", () => {
                const rabbit = CryptoJS.algo.Rabbit.createEncryptor(
                    CryptoJS.enc.Hex.parse("00000000000000000000000000000000")
                );
                const p1 = rabbit.process(CryptoJS.enc.Hex.parse("000000000000"));
                const p2 = rabbit.process(CryptoJS.enc.Hex.parse("0000000000"));
                const p3 = rabbit.process(CryptoJS.enc.Hex.parse("0000000000"));
                const p4 = rabbit.finalize();
                pm.expect(p1.toString()).to.equal("02f74a1c2645");
                pm.expect(p2.toString()).to.equal("6bf5ecd6a5");
                pm.expect(p3.toString()).to.equal("36f05457b1");
                pm.expect(p4.sigBytes).to.equal(0);
                pm.expect(p1.concat(p2).concat(p3).concat(p4).toString())
                    .to.equal("02f74a1c26456bf5ecd6a536f05457b1");
            });
            pm.test("AES CBC NoPadding streaming encryptor / decryptor", () => {
                const key = CryptoJS.enc.Hex.parse("2b7e151628aed2a6abf7158809cf4f3c");
                const iv = CryptoJS.enc.Hex.parse("000102030405060708090a0b0c0d0e0f");
                const msg = CryptoJS.enc.Hex.parse("6bc1bee22e409f96e93d7e117393172a");
                const cfg = { iv, mode: CryptoJS.mode.CBC, padding: CryptoJS.pad.NoPadding };
                const enc = CryptoJS.algo.AES.createEncryptor(key, cfg);
                const e1 = enc.process(CryptoJS.enc.Hex.parse("6bc1bee22e409f96"));
                const e2 = enc.process(CryptoJS.enc.Hex.parse("e93d7e117393172a"));
                const e3 = enc.finalize();
                pm.expect(e1.sigBytes).to.equal(0);
                pm.expect(e2.toString()).to.equal("7649abac8119b246cee98e9b12e9197d");
                pm.expect(e3.sigBytes).to.equal(0);
                const dec = CryptoJS.algo.AES.createDecryptor(key, cfg);
                const d1 = dec.process(CryptoJS.enc.Hex.parse("7649abac"));
                const d2 = dec.process(CryptoJS.enc.Hex.parse("8119b246cee98e9b12e9197d"));
                const d3 = dec.finalize();
                pm.expect(d1.sigBytes).to.equal(0);
                pm.expect(d2.toString()).to.equal(msg.toString());
                pm.expect(d3.sigBytes).to.equal(0);
            });
            pm.test("AES Pkcs7 progressive encrypt/decrypt emits blocks and holds pad block", () => {
                const key = CryptoJS.enc.Hex.parse("2b7e151628aed2a6abf7158809cf4f3c");
                const iv = CryptoJS.enc.Hex.parse("000102030405060708090a0b0c0d0e0f");
                const cfg = { iv, mode: CryptoJS.mode.CBC, padding: CryptoJS.pad.Pkcs7 };
                const enc = CryptoJS.algo.AES.createEncryptor(key, cfg);
                const e1 = enc.process(CryptoJS.enc.Utf8.parse("0123456789abcde"));
                const e2 = enc.process(CryptoJS.enc.Utf8.parse("f"));
                const e3 = enc.finalize();
                pm.expect(e1.sigBytes).to.equal(0);
                pm.expect(e2.sigBytes).to.equal(16);
                pm.expect(e3.sigBytes).to.equal(16);
                const full = e2.concat(e3);
                const dec = CryptoJS.algo.AES.createDecryptor(key, cfg);
                const d1 = dec.process(full);
                const d2 = dec.finalize();
                pm.expect(d1.toString(CryptoJS.enc.Utf8)).to.equal("0123456789abcdef");
                pm.expect(d2.sigBytes).to.equal(0);
                const hex = full.toString();
                const decSplit = CryptoJS.algo.AES.createDecryptor(key, cfg);
                const s1 = decSplit.process(CryptoJS.enc.Hex.parse(hex.slice(0, 18)));
                const s2 = decSplit.process(CryptoJS.enc.Hex.parse(hex.slice(18)));
                const s3 = decSplit.finalize();
                pm.expect(s1.concat(s2).concat(s3).toString(CryptoJS.enc.Utf8))
                    .to.equal("0123456789abcdef");
            });
            pm.test("TripleDES CBC/CTR/CFB/OFB streaming matches one-shot", () => {
                const key = CryptoJS.enc.Hex.parse("0123456789abcdeffedcba987654321089abcdef01234567");
                const iv = CryptoJS.enc.Hex.parse("0102030405060708");
                const msg = "hello world 3des";
                for (const mode of [CryptoJS.mode.CBC, CryptoJS.mode.CTR, CryptoJS.mode.CFB, CryptoJS.mode.OFB]) {
                    const one = CryptoJS.TripleDES.encrypt(msg, key, { iv, mode }).ciphertext.toString();
                    const enc = CryptoJS.algo.TripleDES.createEncryptor(key, { iv, mode });
                    const a = enc.process(CryptoJS.enc.Utf8.parse("hello"));
                    const b = enc.process(CryptoJS.enc.Utf8.parse(" world 3des"));
                    const c = enc.finalize();
                    pm.expect(a.sigBytes).to.equal(0);
                    pm.expect(b.sigBytes).to.equal(16);
                    pm.expect(c.sigBytes).to.equal(8);
                    pm.expect(b.concat(c).toString()).to.equal(one);
                    const hex = b.concat(c).toString();
                    const dec = CryptoJS.algo.TripleDES.createDecryptor(key, { iv, mode });
                    const p1 = dec.process(CryptoJS.enc.Hex.parse(hex.slice(0, 6)));
                    const p2 = dec.process(CryptoJS.enc.Hex.parse(hex.slice(6)));
                    const p3 = dec.finalize();
                    pm.expect(p1.sigBytes).to.equal(0);
                    pm.expect(p2.sigBytes).to.equal(16);
                    pm.expect(p3.sigBytes).to.equal(0);
                    pm.expect(p2.concat(p3).toString(CryptoJS.enc.Utf8)).to.equal(msg);
                }
            });
            pm.test("AES ZeroPadding progressive decrypt trims trailing zeros", () => {
                const key = CryptoJS.enc.Hex.parse("2b7e151628aed2a6abf7158809cf4f3c");
                const iv = CryptoJS.enc.Hex.parse("000102030405060708090a0b0c0d0e0f");
                const cfg = { iv, mode: CryptoJS.mode.CBC, padding: CryptoJS.pad.ZeroPadding };
                const enc = CryptoJS.algo.AES.createEncryptor(key, cfg);
                const ct = enc.process(CryptoJS.enc.Hex.parse("010203")).concat(enc.finalize());
                pm.expect(ct.sigBytes).to.equal(16);
                const dec = CryptoJS.algo.AES.createDecryptor(key, cfg);
                const p1 = dec.process(ct);
                const p2 = dec.finalize();
                pm.expect(p1.toString()).to.equal("010203");
                pm.expect(p2.sigBytes).to.equal(0);
            });
            pm.test("AES passphrase progressive ciphertext matches one-shot", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                const enc = CryptoJS.algo.AES.createEncryptor("secret", { salt });
                const c1 = enc.process(CryptoJS.enc.Utf8.parse("hello"));
                const c2 = enc.finalize();
                const one = CryptoJS.AES.encrypt("hello", "secret", { salt });
                pm.expect(c1.sigBytes).to.equal(0);
                pm.expect(c1.concat(c2).toString()).to.equal(one.ciphertext.toString());
                const dec = CryptoJS.algo.AES.createDecryptor("secret", { salt });
                const p1 = dec.process(c1.concat(c2));
                const p2 = dec.finalize();
                pm.expect(p1.concat(p2).toString(CryptoJS.enc.Utf8)).to.equal("hello");
                const decHeader = CryptoJS.algo.AES.createDecryptor("secret");
                const h0 = decHeader.process(CryptoJS.enc.Hex.parse("53616c7465645f5f"));
                const h1 = decHeader.process(
                    CryptoJS.enc.Hex.parse("0011223344556677").concat(c1.concat(c2))
                );
                const h2 = decHeader.finalize();
                pm.expect(h0.sigBytes).to.equal(0);
                pm.expect(h1.concat(h2).toString(CryptoJS.enc.Utf8)).to.equal("hello");
            });
            pm.test("RC4Drop and RabbitLegacy streaming emit chunks progressively", () => {
                const key = CryptoJS.enc.Latin1.parse("Key");
                const enc = CryptoJS.algo.RC4Drop.createEncryptor(key, { drop: 1 });
                const r1 = enc.process(CryptoJS.enc.Latin1.parse("Plain"));
                const r2 = enc.process(CryptoJS.enc.Latin1.parse("text"));
                const r3 = enc.finalize();
                pm.expect(r1.sigBytes).to.equal(5);
                pm.expect(r2.sigBytes).to.equal(4);
                pm.expect(r3.sigBytes).to.equal(0);
                const expected = CryptoJS.RC4Drop.encrypt("Plaintext", key, { drop: 1 });
                pm.expect(r1.concat(r2).concat(r3).toString()).to.equal(expected.ciphertext.toString());

                const legacy = CryptoJS.algo.RabbitLegacy.createEncryptor(
                    CryptoJS.enc.Hex.parse("c09b0043e9e9ab0187e0c73383957415")
                );
                const l1 = legacy.process(CryptoJS.enc.Hex.parse("0000000000000000"));
                const l2 = legacy.process(CryptoJS.enc.Hex.parse("0000000000000000"));
                const l3 = legacy.finalize();
                pm.expect(l1.sigBytes).to.equal(8);
                pm.expect(l2.sigBytes).to.equal(8);
                pm.expect(l3.sigBytes).to.equal(0);
                pm.expect(l1.concat(l2).concat(l3).toString())
                    .to.equal("9b60d002fd5ceb32accd41a0cd0db10c");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 7, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_sha224_sha384_sha3_and_ripemd160_match_known_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("SHA224 / SHA384 / RIPEMD160 vectors", () => {
                pm.expect(CryptoJS.SHA224("").toString()).to.equal("d14a028c2a3a2bc9476102bb288234c415a2b01f828ea62ac5b3e42f");
                pm.expect(CryptoJS.SHA224("abc").toString()).to.equal("23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7");
                pm.expect(CryptoJS.SHA384("").toString()).to.equal("38b060a751ac96384cd9327eb1b1e36a21fdb71114be07434c0cc7bf63f6e1da274edebfe76f65fbd51ad2f14898b95b");
                pm.expect(CryptoJS.SHA384("abc").toString()).to.equal("cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7");
                pm.expect(CryptoJS.RIPEMD160("").toString()).to.equal("9c1185a5c5e9fc54612808977ee8f548b2258d31");
                pm.expect(CryptoJS.RIPEMD160("The quick brown fox jumps over the lazy dog").toString())
                    .to.equal("37f332f68db77bd9d7edd4969571ad671cf9dd3b");
            });
            pm.test("SHA3 outputLength vectors", () => {
                pm.expect(CryptoJS.SHA3("", { outputLength: 512 }).toString()).to.equal(
                    "0eab42de4c3ceb9235fc91acffe746b29c29a8c366b7c60e4e67c466f36a4304c00fa9caf9d87976ba469bcbe06713b435f091ef2769fb160cdab33d3670680e"
                );
                pm.expect(CryptoJS.SHA3("", { outputLength: 384 }).toString()).to.equal(
                    "2c23146a63a29acf99e73b88f8c24eaa7dc60aa771780ccc006afbfa8fe2479b2dd2b21362337441ac12b515911957ff"
                );
                pm.expect(CryptoJS.SHA3("", { outputLength: 256 }).toString()).to.equal(
                    "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
                );
                pm.expect(CryptoJS.SHA3("", { outputLength: 224 }).toString()).to.equal(
                    "f71837502ba8e10837bdd8d365adb85591895602fc552b48b7390abd"
                );
                pm.expect(CryptoJS.SHA3("abc").toString()).to.equal(
                    "18587dc2ea106b9a1563e32b3312421ca164c7f1f07bc922a9c83d77cea3a1e5d0c69910739025372dc14ac9642629379540c17e2a65b19d77aa511a9d00bb96"
                );
            });
            pm.test("HMAC SHA224 / SHA384 RFC 4231 vectors", () => {
                const key = "\x0b".repeat(20);
                pm.expect(CryptoJS.HmacSHA224("Hi There", key).toString()).to.equal(
                    "896fb1128abbdf196832107cd49df33f47b4b1169912ba4f53684b22"
                );
                pm.expect(CryptoJS.HmacSHA384("Hi There", key).toString()).to.equal(
                    "afd03944d84895626b0825f4ab46907f15f9dadbe4101ec682aa034c7cebc59cfaea9ea9076ede7f4af152e8b2fa9cb6"
                );
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_des_and_blowfish_match_known_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("DES ECB vectors", () => {
                const cfg = { mode: CryptoJS.mode.ECB, padding: CryptoJS.pad.NoPadding };
                const cases = [
                    ["8000000000000000", "0000000000000000", "95a8d72813daa94d"],
                    ["0000000000002000", "0000000000000000", "1de5279dae3bed6f"],
                    ["0000000000000000", "0000000000002000", "1d1ca853ae7c0c5f"],
                    ["3232323232323232", "3232323232323232", "ac978c247863388f"],
                ];
                for (const [keyHex, dataHex, expected] of cases) {
                    const key = CryptoJS.enc.Hex.parse(keyHex);
                    const encrypted = CryptoJS.DES.encrypt(CryptoJS.enc.Hex.parse(dataHex), key, cfg);
                    pm.expect(encrypted.ciphertext.toString()).to.equal(expected);
                    pm.expect(CryptoJS.DES.decrypt(encrypted, key, cfg).toString()).to.equal(dataHex);
                }
            });
            pm.test("Blowfish ECB vectors and streaming", () => {
                const cfg = { mode: CryptoJS.mode.ECB, padding: CryptoJS.pad.NoPadding };
                const key = CryptoJS.enc.Hex.parse("0000000000000000");
                const encrypted = CryptoJS.Blowfish.encrypt(CryptoJS.enc.Hex.parse("0000000000000000"), key, cfg);
                pm.expect(encrypted.ciphertext.toString()).to.equal("4ef997456198dd78");
                pm.expect(CryptoJS.Blowfish.decrypt(encrypted, key, cfg).toString()).to.equal("0000000000000000");
                const ffKey = CryptoJS.enc.Hex.parse("ffffffffffffffff");
                pm.expect(CryptoJS.Blowfish.encrypt(CryptoJS.enc.Hex.parse("ffffffffffffffff"), ffKey, cfg).ciphertext.toString())
                    .to.equal("51866fd5b85ecb8a");

                const enc = CryptoJS.algo.Blowfish.createEncryptor(key, cfg);
                const streamed = enc
                    .process(CryptoJS.enc.Hex.parse("00000000"))
                    .concat(enc.process(CryptoJS.enc.Hex.parse("00000000")))
                    .concat(enc.finalize());
                pm.expect(streamed.toString()).to.equal("4ef997456198dd78");
            });
            pm.test("DES / Blowfish passphrase roundtrip", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                const des = CryptoJS.DES.encrypt("hello des", "secret", { salt });
                pm.expect(des.toString().startsWith("U2FsdGVkX1")).to.be.true;
                pm.expect(CryptoJS.DES.decrypt(des.toString(), "secret").toString(CryptoJS.enc.Utf8))
                    .to.equal("hello des");
                const fish = CryptoJS.Blowfish.encrypt("hello fish", "secret", { salt });
                pm.expect(fish.toString().startsWith("U2FsdGVkX1")).to.be.true;
                pm.expect(CryptoJS.Blowfish.decrypt(fish.toString(), "secret").toString(CryptoJS.enc.Utf8))
                    .to.equal("hello fish");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn crypto_js_aes_and_tripledes_match_known_vectors() {
        let out = run_tests(
            r#"
            const CryptoJS = require("crypto-js");
            pm.test("AES CBC NoPadding NIST vector", () => {
                const key = CryptoJS.enc.Hex.parse("2b7e151628aed2a6abf7158809cf4f3c");
                const iv = CryptoJS.enc.Hex.parse("000102030405060708090a0b0c0d0e0f");
                const msg = CryptoJS.enc.Hex.parse("6bc1bee22e409f96e93d7e117393172a");
                const encrypted = CryptoJS.AES.encrypt(msg, key, {
                    iv,
                    mode: CryptoJS.mode.CBC,
                    padding: CryptoJS.pad.NoPadding,
                });
                pm.expect(encrypted.toString(CryptoJS.enc.Hex)).to.equal("7649abac8119b246cee98e9b12e9197d");
                pm.expect(CryptoJS.AES.decrypt(encrypted, key, {
                    iv,
                    mode: CryptoJS.mode.CBC,
                    padding: CryptoJS.pad.NoPadding,
                }).toString(CryptoJS.enc.Hex)).to.equal("6bc1bee22e409f96e93d7e117393172a");
            });
            pm.test("AES ECB vector", () => {
                const key = CryptoJS.enc.Hex.parse("2b7e151628aed2a6abf7158809cf4f3c");
                const msg = CryptoJS.enc.Hex.parse("6bc1bee22e409f96e93d7e117393172a");
                const encrypted = CryptoJS.AES.encrypt(msg, key, {
                    mode: CryptoJS.mode.ECB,
                    padding: CryptoJS.pad.NoPadding,
                });
                pm.expect(encrypted.toString(CryptoJS.enc.Hex)).to.equal("3ad77bb40d7a3660a89ecaf32466ef97");
                pm.expect(CryptoJS.AES.decrypt(encrypted.toString(CryptoJS.enc.Base64), key, {
                    mode: CryptoJS.mode.ECB,
                    padding: CryptoJS.pad.NoPadding,
                }).toString(CryptoJS.enc.Hex)).to.equal("6bc1bee22e409f96e93d7e117393172a");
            });
            pm.test("AES OpenSSL passphrase known ciphertext", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                const encrypted = CryptoJS.AES.encrypt("hello", "secret", { salt });
                pm.expect(encrypted.toString()).to.equal("U2FsdGVkX18AESIzRFVmd9PkH1U2ExPjRl0H4q80cy8=");
                pm.expect(CryptoJS.AES.decrypt("U2FsdGVkX18AESIzRFVmd9PkH1U2ExPjRl0H4q80cy8=", "secret").toString(CryptoJS.enc.Utf8)).to.equal("hello");
            });
            pm.test("TripleDES CBC OpenSSL passphrase known ciphertext", () => {
                const salt = CryptoJS.enc.Hex.parse("0011223344556677");
                const encrypted = CryptoJS.TripleDES.encrypt("hello 3des", "secret", { salt });
                pm.expect(encrypted.toString()).to.equal("U2FsdGVkX18AESIzRFVmd9mpPjGI9FCmGi5d0y5A/5g=");
                pm.expect(CryptoJS.TripleDES.decrypt("U2FsdGVkX18AESIzRFVmd9mpPjGI9FCmGi5d0y5A/5g=", "secret").toString(CryptoJS.enc.Utf8)).to.equal("hello 3des");
            });
            pm.test("TripleDES explicit key and CTR/CFB/OFB modes", () => {
                const key = CryptoJS.enc.Hex.parse("0123456789abcdeffedcba987654321089abcdef01234567");
                const iv = CryptoJS.enc.Hex.parse("0102030405060708");
                const msg = "hello world 3des";
                for (const mode of [CryptoJS.mode.CBC, CryptoJS.mode.CTR, CryptoJS.mode.CFB, CryptoJS.mode.OFB]) {
                    const enc = CryptoJS.TripleDES.encrypt(msg, key, { iv, mode });
                    const dec = CryptoJS.TripleDES.decrypt(enc, key, { iv, mode });
                    pm.expect(dec.toString(CryptoJS.enc.Utf8)).to.equal(msg);
                }
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 5, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn lodash_module_covers_common_collection_and_object_helpers() {
        let out = run_tests(
            r#"
            const _ = require("lodash");
            const { get, set, map, filter, groupBy, sortBy, uniqBy, merge, cloneDeep, isEqual } = require("lodash");
            pm.test("objects", () => {
                const obj = { a: { b: [{ c: 3 }, { c: 1 }, { c: 2 }] } };
                pm.expect(get(obj, "a.b[1].c")).to.equal(1);
                pm.expect(get(obj, "a.x.y", "fallback")).to.equal("fallback");
                pm.expect(_.has(obj, "a.b[0].c")).to.be.true;
                set(obj, "a.d.e", 9);
                pm.expect(obj.a.d.e).to.equal(9);
                const src = { x: 1, nested: { y: 2 } };
                const copy = cloneDeep(src);
                copy.nested.y = 99;
                pm.expect(src.nested.y).to.equal(2);
                pm.expect(merge({ a: { b: 1 } }, { a: { c: 2 } })).to.eql({ a: { b: 1, c: 2 } });
                pm.expect(isEqual([1, { a: 2 }], [1, { a: 2 }])).to.be.true;
                pm.expect(_.pick({ a: 1, b: 2, c: 3 }, ["a", "c"])).to.eql({ a: 1, c: 3 });
                pm.expect(_.omit({ a: 1, b: 2 }, "b")).to.eql({ a: 1 });
            });
            pm.test("collections", () => {
                const users = [{ n: "b", age: 30 }, { n: "a", age: 20 }, { n: "c", age: 30 }];
                pm.expect(map(users, "n")).to.eql(["b", "a", "c"]);
                pm.expect(filter(users, { age: 30 }).length).to.equal(2);
                pm.expect(_.find(users, ["n", "c"]).age).to.equal(30);
                pm.expect(sortBy(users, "age", "n").map((u) => u.n)).to.eql(["a", "b", "c"]);
                pm.expect(uniqBy(users, "age").length).to.equal(2);
                pm.expect(groupBy(users, "age")["30"].length).to.equal(2);
                pm.expect(require("lodash/get")({ a: { b: 5 } }, "a.b")).to.equal(5);
                pm.expect(_.range(1, 4)).to.eql([1, 2, 3]);
                pm.expect(_.flattenDeep([1, [2, [3]]])).to.eql([1, 2, 3]);
                pm.expect(_.chunk([1, 2, 3, 4, 5], 2)).to.eql([[1, 2], [3, 4], [5]]);
                pm.expect(_.camelCase("hello_world-test")).to.equal("helloWorldTest");
                pm.expect(_.snakeCase("helloWorld")).to.equal("hello_world");
                pm.expect(_.reduce([1, 2, 3], (a, b) => a + b, 0)).to.equal(6);
                pm.expect(_.difference([1, 2, 3], [2])).to.eql([1, 3]);
                pm.expect(_.sumBy(users, "age")).to.equal(80);
                pm.expect(_.max([1, 9, 3])).to.equal(9);
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn moment_module_formats_and_shifts_dates() {
        let out = run_tests(
            r#"
            const moment = require("moment");
            pm.test("moment", () => {
                const m = moment.utc("2026-12-26T08:14:22Z");
                pm.expect(m.format("YYYY-MM-DD HH:mm:ss")).to.equal("2026-12-26 08:14:22");
                pm.expect(m.format("[at] HH:mm")).to.equal("at 08:14");
                pm.expect(m.clone().add(2, "days").format("YYYY-MM-DD")).to.equal("2026-12-28");
                pm.expect(m.clone().subtract(30, "minutes").format("HH:mm")).to.equal("07:44");
                pm.expect(m.unix()).to.equal(1798272862);
                pm.expect(m.toISOString()).to.equal("2026-12-26T08:14:22.000Z");
                pm.expect(moment.isMoment(m)).to.be.true;
                pm.expect(moment.utc(0).format("YYYY-MM-DD")).to.equal("1970-01-01");
                pm.expect(m.clone().startOf("day").format("HH:mm")).to.equal("00:00");
                pm.expect(m.clone().endOf("day").format("HH:mm:ss")).to.equal("23:59:59");
                pm.expect(moment.utc("2026-12-26T08:14:22Z").format("ddd D MMM YYYY")).to.equal("Sat 26 Dec 2026");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
    }

    #[test]
    fn unknown_require_reports_supported_modules() {
        let out = run_tests(
            r#"
            pm.test("unknown require", () => {
                let msg = "";
                try { require("left-pad"); } catch (e) { msg = String(e.message || e); }
                pm.expect(msg).to.include("暂不兼容");
                pm.expect(msg).to.include("cheerio");
                pm.expect(msg).to.include("xml2js");
                pm.expect(msg).to.include("ajv");
                pm.expect(msg).to.include("tv4");
                pm.expect(msg).to.include("qs");
                pm.expect(msg).to.include("he");
                pm.expect(msg).to.include("chai");
                pm.expect(msg).to.include("csv-parse/lib/sync");
                pm.expect(msg).to.include("buffer");
                pm.expect(msg).to.include("querystring");
                pm.expect(msg).to.include("path");
                pm.expect(msg).to.include("assert");
                pm.expect(msg).to.include("crypto");
                pm.expect(msg).to.include("url");
                pm.expect(msg).to.include("util");
                pm.expect(msg).to.include("events");
                let lodashMsg = "";
                try { require("lodash/notARealFn"); } catch (e) { lodashMsg = String(e.message || e); }
                pm.expect(lodashMsg).to.include("notARealFn");
            });
            "#,
        );
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
    }

    #[test]
    fn script_compatibility_scan_reports_require_modules_and_unsupported_apis() {
        let a = r#"
            // require("comment-only") should be ignored
            const note = "require('also-ignored')";
            const get = require('lodash/get');
            const Crypto = require("crypto-js");
            pm.execution.setNextRequest("next");
            require('left-pad');
            CryptoJS.AES.encrypt("x", "k");
            CryptoJS.TripleDES.encrypt("x", "k");
            pm.visualizer.set(template, data);
        "#;
        let b = r#"
            const xml2js = require("xml2js");
            const cheerio = require('cheerio');
            const ajv = require("ajv");
            const tv4 = require("tv4");
            const qs = require("qs");
            const he = require("he");
            const chai = require("chai");
            const csv = require("csv-parse/lib/sync");
            pm.sendRequest("http://example.com");
            require('left-pad');
            pm.execution.skipRequest();
        "#;
        let report = analyze_script_compatibility(&[
            ("请求 A · Pre-request", a),
            ("请求 B · Tests", b),
        ]);
        assert_eq!(report.scripts_scanned, 2);
        assert_eq!(
            report.total_chars,
            a.chars().count() + b.chars().count()
        );
        let modules: Vec<(&str, bool)> = report
            .require_modules
            .iter()
            .map(|m| (m.name.as_str(), m.supported))
            .collect();
        assert_eq!(
            modules,
            vec![
                ("lodash/get", true),
                ("crypto-js", true),
                ("left-pad", false),
                ("xml2js", true),
                ("cheerio", true),
                ("ajv", true),
                ("tv4", true),
                ("qs", true),
                ("he", true),
                ("chai", true),
                ("csv-parse/lib/sync", true),
            ]
        );
        assert!(!report
            .require_modules
            .iter()
            .any(|m| m.name.contains("ignored")));
        assert_eq!(
            report
                .unsupported_apis
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            vec!["pm.visualizer"]
        );
        assert_eq!(report.warnings.len(), 2);
        assert!(report.warnings[0].contains("请求 A · Pre-request"));
        assert!(report.warnings[0].contains("left-pad"));
        assert!(!report.warnings.iter().any(|w| w.contains("CryptoJS")));
        assert!(report.warnings.iter().any(|w| w.contains("pm.visualizer")));
        assert!(report.has_issues());
        assert_eq!(report.supported_require_count(), 10);
        assert_eq!(report.unsupported_require_count(), 1);
        assert_eq!(report.issues_count(), 2);
    }

    #[test]
    fn script_compatibility_scan_handles_clean_and_empty_scripts() {
        let report = analyze_script_compatibility(&[
            ("集合 Pre-request", "pm.environment.get('x');"),
            ("空脚本", "   \n  "),
        ]);
        assert_eq!(report.scripts_scanned, 1);
        assert!(!report.has_issues());
        assert!(report.require_modules.is_empty());
        assert!(report.unsupported_apis.is_empty());
        assert!(report.warnings.is_empty());

        let empty = analyze_script_compatibility(&[]);
        assert_eq!(empty, ScriptCompatibilityReport::default());
        assert!(!empty.has_issues());
        assert_eq!(empty.issues_count(), 0);

        assert!(require_module_supported("lodash"));
        assert!(require_module_supported("lodash/get"));
        assert!(require_module_supported("crypto-js"));
        assert!(require_module_supported("uuid/v4"));
        assert!(require_module_supported("qs"));
        assert!(require_module_supported("he"));
        assert!(require_module_supported("chai"));
        assert!(require_module_supported("csv-parse/lib/sync"));
        assert!(require_module_supported("csv-parse/sync"));
        assert!(require_module_supported("csv-parse"));
        assert!(require_module_supported("buffer"));
        assert!(require_module_supported("node:buffer"));
        assert!(require_module_supported("querystring"));
        assert!(require_module_supported("path"));
        assert!(require_module_supported("assert"));
        assert!(require_module_supported("assert/strict"));
        assert!(require_module_supported("crypto"));
        assert!(require_module_supported("node:crypto"));
        assert!(require_module_supported("url"));
        assert!(require_module_supported("node:url"));
        assert!(require_module_supported("util"));
        assert!(require_module_supported("events"));
        assert!(require_module_supported("os"));
        assert!(require_module_supported("node:os"));
        assert!(require_module_supported("string_decoder"));
        assert!(require_module_supported("node:string_decoder"));
        assert!(require_module_supported("zlib"));
        assert!(require_module_supported("node:zlib"));
        assert!(require_module_supported("process"));
        assert!(require_module_supported("node:process"));
        assert!(require_module_supported("stream"));
        assert!(require_module_supported("node:stream"));
        assert!(require_module_supported("stream/promises"));
        assert!(require_module_supported("node:stream/promises"));
        assert!(!require_module_supported("left-pad"));
        assert!(!require_module_supported("axios"));
    }

    #[test]
    fn qs_and_he_modules_parse_stringify_and_decode_entities() {
        let out = run_tests(
            r#"
            const qs = require("qs");
            const he = require("he");
            pm.test("qs parse flat, nested and repeated keys", () => {
                const flat = qs.parse("a=1&b=two+words&c=");
                pm.expect(flat).to.eql({ a: "1", b: "two words", c: "" });
                const nested = qs.parse("user[name]=Ada&user[roles][0]=admin&user[roles][1]=dev");
                pm.expect(nested.user.name).to.equal("Ada");
                pm.expect(nested.user.roles).to.eql(["admin", "dev"]);
                const repeated = qs.parse("a=1&a=2&tags[]=x&tags[]=y&encoded%5Bkey%5D=v");
                pm.expect(repeated.a).to.eql(["1", "2"]);
                pm.expect(repeated.tags).to.eql(["x", "y"]);
                pm.expect(repeated.encoded.key).to.equal("v");
                pm.expect(qs.parse("a.b.c=1", { allowDots: true }).a.b.c).to.equal("1");
                pm.expect(qs.parse("vals=1,2,3", { comma: true }).vals).to.eql(["1", "2", "3"]);
                pm.expect(qs.parse("?x=1", { ignoreQueryPrefix: true }).x).to.equal("1");
                pm.expect(qs.parse("a=1&b=2&c=3", { parameterLimit: 2 })).to.eql({ a: "1", b: "2" });
                const safe = qs.parse("__proto__[polluted]=1&constructor[prototype][x]=2&ok=3");
                pm.expect(({}).polluted).to.equal(undefined);
                pm.expect(safe.ok).to.equal("3");
            });
            pm.test("qs stringify supports nesting, arrays and options", () => {
                pm.expect(qs.stringify({ a: "1", b: "two words" })).to.equal("a=1&b=two%20words");
                pm.expect(qs.stringify({ a: { b: "c" }, tags: ["x", "y"] }, { encodeValuesOnly: true }))
                    .to.equal("a[b]=c&tags[0]=x&tags[1]=y");
                pm.expect(qs.stringify({ tags: ["x", "y"] }, { arrayFormat: "brackets", encodeValuesOnly: true }))
                    .to.equal("tags[]=x&tags[]=y");
                pm.expect(qs.stringify({ tags: ["x", "y"] }, { arrayFormat: "repeat", encodeValuesOnly: true }))
                    .to.equal("tags=x&tags=y");
                pm.expect(qs.stringify({ tags: ["x", "y"] }, { arrayFormat: "comma", encodeValuesOnly: true }))
                    .to.equal("tags=x,y");
                pm.expect(qs.stringify({ a: { b: "c" } }, { allowDots: true, encodeValuesOnly: true }))
                    .to.equal("a.b=c");
                pm.expect(qs.stringify({ a: null, b: 1 }, { skipNulls: true })).to.equal("b=1");
                pm.expect(qs.stringify({ a: null, b: 1 }, { strictNullHandling: true })).to.equal("a&b=1");
                pm.expect(qs.stringify({ a: "two words" }, { encode: false })).to.equal("a=two words");
                pm.expect(qs.stringify({ a: "1" }, { encoder: (s, def, cs, type) => type + ":" + s.toUpperCase() }))
                    .to.equal("key:A=value:1");
            });
            pm.test("he decode / encode handles numeric, named and special entities", () => {
                pm.expect(he.decode("Tom &amp; Jerry &lt;3 &#65; &#x1F600; &copy; &nbsp;"))
                    .to.equal("Tom & Jerry <3 A " + String.fromCodePoint(0x1f600) + " \u00a9 \u00a0");
                pm.expect(he.decode("&#xD800;&#99999999;")).to.equal("\uFFFD\uFFFD");
                pm.expect(he.decode("a &amp b &AMP; c", { isAttributeValue: true }))
                    .to.equal("a & b & c");
                pm.expect(he.unescape("&hearts;")).to.equal("\u2665");
                pm.expect(he.encode('<a href="x">&</a>')).to.equal("&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;");
                pm.expect(he.encode("\u00a9")).to.equal("&#xA9;");
                pm.expect(he.encode("\u00a9", { useNamedReferences: true })).to.equal("&copy;");
                pm.expect(he.encode("\u00a9", { decimal: true })).to.equal("&#169;");
                pm.expect(he.encode("caf\u00e9", { useNamedReferences: true })).to.equal("caf&eacute;");
                pm.expect(he.escape("<a>&\"'")).to.equal("&lt;a&gt;&amp;&quot;&#x27;");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn chai_and_csv_parse_sync_modules_work() {
        let out = run_tests(
            r#"
            const chai = require("chai");
            const assert = chai.assert;
            const parseCsv = require("csv-parse/lib/sync");
            pm.test("chai expect and assert", () => {
                chai.expect([1, 2]).to.deep.equal([1, 2]);
                chai.expect("abc").to.include("b");
                assert.equal(2, "2");
                assert.strictEqual("a", "a");
                assert.deepEqual({ a: [1] }, { a: [1] });
                assert.isTrue(true);
                assert.isArray([1]);
                assert.include("hello", "ell");
                assert.match("abc123", /\d+/);
                let failed = "";
                try { assert.equal(1, 2, "nope"); } catch (e) { failed = String(e.message || e); }
                pm.expect(failed).to.include("nope");
                let expectFailed = false;
                try { chai.expect(1).to.equal(2); } catch (e) { expectFailed = true; }
                pm.expect(expectFailed).to.be.true;
                let throwsFailed = false;
                try { assert.throws(() => { throw new Error("boom"); }, /boom/); } catch (e) { throwsFailed = true; }
                pm.expect(throwsFailed).to.be.false;
                let failMsg = "";
                try { chai.expect.fail("a", "b", "custom failure"); } catch (e) { failMsg = String(e.message || e); }
                pm.expect(failMsg).to.include("custom failure");
            });
            pm.test("csv-parse/lib/sync arrays, quoting and columns", () => {
                const rows = parseCsv('name,age\n"Ada, Lovelace",36\n"Bob ""B""",41\n');
                pm.expect(rows).to.eql([
                    ["name", "age"],
                    ["Ada, Lovelace", "36"],
                    ['Bob "B"', "41"],
                ]);
                const { parse: parseAlso } = require("csv-parse");
                const objects = parseAlso("name;age\r\nAda;36\r\n\r\nBob;41\r\n", {
                    delimiter: ";",
                    columns: true,
                    skip_empty_lines: true,
                });
                pm.expect(objects).to.eql([
                    { name: "Ada", age: "36" },
                    { name: "Bob", age: "41" },
                ]);
                const named = require("csv-parse/sync")("1| true |x\n2|false|y", {
                    delimiter: "|",
                    columns: ["id", "flag", "label"],
                    trim: true,
                    cast: true,
                });
                pm.expect(named[0]).to.eql({ id: 1, flag: true, label: "x" });
                pm.expect(named[1]).to.eql({ id: 2, flag: false, label: "y" });
                const relaxed = parseCsv("a,b\n1\n2,3,4", { relax_column_count: true });
                pm.expect(relaxed.length).to.equal(3);
                pm.expect(relaxed[1]).to.eql(["1"]);
                pm.expect(relaxed[2]).to.eql(["2", "3", "4"]);
                let err = "";
                try { parseCsv("a,b\n1,2,3"); } catch (e) { err = String(e.message || e); }
                pm.expect(err).to.include("column count");
                let quoteErr = "";
                try { parseCsv('a,"unclosed'); } catch (e) { quoteErr = String(e.message || e); }
                pm.expect(quoteErr).to.include("unclosed");
                const bom = parseCsv("\uFEFFa,b\n1,2", { bom: true });
                pm.expect(bom[0]).to.eql(["a", "b"]);
                const custom = parseCsv("a=1||b=2||a=3", {
                    delimiter: "=",
                    record_delimiter: "||",
                    columns: ["k", "v"],
                });
                pm.expect(custom).to.eql([
                    { k: "a", v: "1" },
                    { k: "b", v: "2" },
                    { k: "a", v: "3" },
                ]);
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn node_buffer_querystring_path_assert_and_zlib_modules_work() {
        let out = run_tests(
            r#"
            const nodeBuffer = require("buffer");
            const qs = require("querystring");
            const path = require("path");
            const assert = require("assert");
            const zlib = require("zlib");
            pm.test("Buffer encodings, alloc, concat, slice and JSON", () => {
                const { Buffer } = nodeBuffer;
                pm.expect(Buffer).to.equal(globalThis.Buffer);
                pm.expect(require("node:buffer").Buffer).to.equal(Buffer);
                pm.expect(Buffer.from("hello").toString("hex")).to.equal("68656c6c6f");
                pm.expect(Buffer.from("hello").toString("base64")).to.equal("aGVsbG8=");
                pm.expect(Buffer.from("68656c6c6f", "hex").toString()).to.equal("hello");
                pm.expect(Buffer.from("aGVsbG8=", "base64").toString()).to.equal("hello");
                pm.expect(Buffer.from("aGVsbG8", "base64url").toString()).to.equal("hello");
                pm.expect(Buffer.from("hello").toString("base64url")).to.equal("aGVsbG8");
                pm.expect(Buffer.from("你好", "utf8").toString("utf8")).to.equal("你好");
                pm.expect(Buffer.byteLength("你好")).to.equal(6);
                pm.expect(Buffer.from([1, 2, 3]).toString("hex")).to.equal("010203");
                pm.expect(Buffer.alloc(4, 0xab).toString("hex")).to.equal("abababab");
                const joined = Buffer.concat([Buffer.from("ab"), Buffer.from([0x63])]);
                pm.expect(joined.toString()).to.equal("abc");
                pm.expect(joined.slice(1).toString()).to.equal("bc");
                pm.expect(joined.subarray(0, 2).toString()).to.equal("ab");
                pm.expect(Buffer.isBuffer(joined)).to.be.true;
                pm.expect(Buffer.isBuffer("abc")).to.be.false;
                pm.expect(Buffer.isEncoding("utf8")).to.be.true;
                pm.expect(Buffer.isEncoding("nope")).to.be.false;
                const json = JSON.parse(JSON.stringify(Buffer.from([1, 2, 3])));
                pm.expect(json).to.eql({ type: "Buffer", data: [1, 2, 3] });
                const utf16 = Buffer.from("Hi", "utf16le");
                pm.expect(utf16.toString("hex")).to.equal("48006900");
                pm.expect(utf16.toString("utf16le")).to.equal("Hi");
            });
            pm.test("Buffer numeric reads/writes, fill, copy, indexOf, compare", () => {
                const Buffer = globalThis.Buffer;
                const b = Buffer.alloc(8);
                b.writeUInt16BE(0x1234, 0);
                b.writeUInt16LE(0xabcd, 2);
                b.writeUInt32BE(0x01020304, 4);
                pm.expect(b.toString("hex")).to.equal("1234cdab01020304");
                pm.expect(b.readUInt16BE(0)).to.equal(0x1234);
                pm.expect(b.readUInt16LE(2)).to.equal(0xabcd);
                pm.expect(b.readUInt32BE(4)).to.equal(0x01020304);
                b.writeUInt8(0xff, 0);
                b.writeUInt32LE(0xdeadbeef, 4);
                pm.expect(b.readUInt8(0)).to.equal(0xff);
                pm.expect(b.readInt8(0)).to.equal(-1);
                pm.expect(b.readUInt32LE(4)).to.equal(0xdeadbeef);
                const signed = Buffer.alloc(4);
                signed.writeUInt32BE(0xfffffffe, 0);
                pm.expect(signed.readInt32BE(0)).to.equal(-2);
                pm.expect(signed.readInt16BE(0)).to.equal(-1);
                const text = Buffer.from("  abc  ");
                text.fill(0x2d, 0, 2);
                pm.expect(text.toString()).to.equal("--abc  ");
                const dest = Buffer.alloc(5, 0x20);
                pm.expect(Buffer.from("xyz").copy(dest, 1)).to.equal(3);
                pm.expect(dest.toString()).to.equal(" xyz ");
                pm.expect(Buffer.from("hello").indexOf("ll")).to.equal(2);
                pm.expect(Buffer.from("hello").includes(Buffer.from("lo"))).to.be.true;
                pm.expect(Buffer.compare(Buffer.from("a"), Buffer.from("b"))).to.equal(-1);
                pm.expect(Buffer.from("same").equals(Buffer.from("same"))).to.be.true;
                pm.expect(Buffer.from("hello").write("hi", 1)).to.equal(2);
                pm.expect(Buffer.from("hello").write("hi", 1, 2, "utf8")).to.equal(2);
            });
            pm.test("querystring parse, stringify, custom separators and limits", () => {
                const parsed = qs.parse("a=1&b=two+words&a=3&c=");
                pm.expect(parsed.a).to.eql(["1", "3"]);
                pm.expect(parsed.b).to.equal("two words");
                pm.expect(parsed.c).to.equal("");
                const custom = qs.parse("x:1;y:2;x:3", ";", ":");
                pm.expect(custom.x).to.eql(["1", "3"]);
                pm.expect(custom.y).to.equal("2");
                const limited = qs.parse("a=1&b=2&c=3", "&", "=", { maxKeys: 2 });
                pm.expect(Object.keys(limited)).to.eql(["a", "b"]);
                pm.expect(qs.stringify({ a: "1", b: ["x", "y"], c: "two words" }))
                    .to.equal("a=1&b=x&b=y&c=two%20words");
                pm.expect(qs.stringify({ a: { x: 1 } })).to.equal("a=%5Bobject%20Object%5D");
                pm.expect(qs.stringify({ a: null, b: undefined, c: 2 })).to.equal("a=&b=&c=2");
                pm.expect(qs.stringify({ a: "1", b: "2" }, ";", ":")).to.equal("a:1;b:2");
                pm.expect(qs.escape("a b&c")).to.equal("a%20b%26c");
                pm.expect(qs.unescape("a%20b%26c")).to.equal("a b&c");
            });
            pm.test("path posix helpers and node assert alias", () => {
                pm.expect(path.join("/a", "b", "../c")).to.equal("/a/c");
                pm.expect(path.normalize("/a//b/./c/../d")).to.equal("/a/b/d");
                pm.expect(path.resolve("/a", "b")).to.equal("/a/b");
                pm.expect(path.resolve("a", "b")).to.equal("/a/b");
                pm.expect(path.isAbsolute("/a")).to.be.true;
                pm.expect(path.isAbsolute("a")).to.be.false;
                pm.expect(path.dirname("/a/b/c.txt")).to.equal("/a/b");
                pm.expect(path.dirname("c.txt")).to.equal(".");
                pm.expect(path.basename("/a/b/c.txt")).to.equal("c.txt");
                pm.expect(path.basename("/a/b/c.txt", ".txt")).to.equal("c");
                pm.expect(path.extname("a.tar.gz")).to.equal(".gz");
                pm.expect(path.relative("/a/b", "/a/b/c/d")).to.equal("c/d");
                pm.expect(path.relative("/a/b/c", "/a/b")).to.equal("..");
                pm.expect(path.parse("/a/b/c.txt")).to.eql({
                    root: "/",
                    dir: "/a/b",
                    base: "c.txt",
                    ext: ".txt",
                    name: "c",
                });
                pm.expect(path.format({ dir: "/a/b", base: "x.js" })).to.equal("/a/b/x.js");
                pm.expect(path.sep).to.equal("/");
                pm.expect(require("node:path").posix.normalize("/a/../b")).to.equal("/b");
                assert.strictEqual(path.posix.normalize("/a/../b"), "/b");
                assert.equal("2", 2);
                assert.deepStrictEqual({ a: [1] }, { a: [1] });
                assert.throws(() => { throw new Error("boom"); }, /boom/);
                let failed = false;
                try { assert.strictEqual(1, 2); } catch (e) { failed = true; }
                pm.expect(failed).to.be.true;
            });
            pm.test("zlib gzip, deflate, raw and async callbacks", async () => {
                const input = Buffer.from("hello zlib 你好".repeat(20));
                const gz = zlib.gzipSync(input);
                pm.expect(gz[0]).to.equal(0x1f);
                pm.expect(gz[1]).to.equal(0x8b);
                pm.expect(zlib.gunzipSync(gz).toString()).to.equal(input.toString());
                pm.expect(zlib.unzipSync(gz).toString()).to.equal(input.toString());
                const deflated = zlib.deflateSync(input);
                pm.expect(zlib.inflateSync(deflated).toString()).to.equal(input.toString());
                pm.expect(zlib.unzipSync(deflated).toString()).to.equal(input.toString());
                const raw = zlib.deflateRawSync(input);
                pm.expect(zlib.inflateRawSync(raw).toString()).to.equal(input.toString());
                const stored = zlib.gzipSync(input, { level: 0 });
                const best = zlib.gzipSync(input, { level: zlib.constants.Z_BEST_COMPRESSION });
                pm.expect(stored.length > best.length).to.be.true;
                const asyncGz = await new Promise((resolve, reject) => {
                    zlib.gzip(input, (err, out) => (err ? reject(err) : resolve(out)));
                });
                pm.expect(zlib.gunzipSync(asyncGz).toString()).to.equal(input.toString());
                const asyncPlain = await new Promise((resolve, reject) => {
                    zlib.gunzip(asyncGz, {}, (err, out) => (err ? reject(err) : resolve(out)));
                });
                pm.expect(asyncPlain.toString()).to.equal(input.toString());
                let syncError = "";
                try { zlib.gunzipSync(Buffer.from("not gzip")); } catch (e) { syncError = String(e.message || e); }
                pm.expect(syncError.length > 0).to.be.true;
                let asyncError = "";
                await new Promise((resolve) => {
                    zlib.inflate(Buffer.from("broken"), (err) => {
                        asyncError = err ? String(err.message || err) : "no error";
                        resolve();
                    });
                });
                pm.expect(asyncError).to.not.equal("no error");
                pm.expect(require("node:zlib")).to.equal(zlib);
                let levelError = false;
                try { zlib.gzipSync(input, { level: 10 }); } catch (e) { levelError = true; }
                pm.expect(levelError).to.be.true;
            });
            pm.test("zlib streaming createGzip, createGunzip, raw and unzip", async () => {
                const input = Buffer.from("stream zlib 你好".repeat(10));
                const collect = (stream) =>
                    new Promise((resolve, reject) => {
                        const chunks = [];
                        stream.on("data", (chunk) => chunks.push(Buffer.from(chunk)));
                        stream.on("end", () => resolve(Buffer.concat(chunks)));
                        stream.on("error", reject);
                    });
                const gzip = zlib.createGzip({ level: 9 });
                const compressedPromise = collect(gzip);
                gzip.write(input.slice(0, 5));
                gzip.end(input.slice(5));
                const compressed = await compressedPromise;
                pm.expect(compressed[0]).to.equal(0x1f);
                pm.expect(compressed[1]).to.equal(0x8b);
                const gunzip = zlib.createGunzip();
                const plainPromise = collect(gunzip);
                gunzip.end(compressed);
                pm.expect((await plainPromise).toString()).to.equal(input.toString());
                const deflate = zlib.createDeflate();
                const deflatedPromise = collect(deflate);
                deflate.end(input);
                const deflated = await deflatedPromise;
                const unzip = zlib.createUnzip();
                const unzippedPromise = collect(unzip);
                unzip.end(deflated);
                pm.expect((await unzippedPromise).toString()).to.equal(input.toString());
                const raw = zlib.createDeflateRaw();
                const rawPromise = collect(raw);
                raw.end(input);
                const rawBytes = await rawPromise;
                const inflateRaw = zlib.createInflateRaw();
                const rawPlainPromise = collect(inflateRaw);
                inflateRaw.end(rawBytes);
                pm.expect((await rawPlainPromise).toString()).to.equal(input.toString());
                const bad = zlib.createGunzip();
                const badError = await new Promise((resolve) => {
                    bad.on("error", (err) => resolve(String(err.message || err)));
                    bad.on("data", () => {});
                    bad.end(Buffer.from("not gzip"));
                });
                pm.expect(badError.length > 0).to.be.true;
            });
            pm.test("zlib brotli sync, async, streams, options and constants", async () => {
                const input = Buffer.from("brotli 压缩测试 hello world ".repeat(30));
                const compressed = zlib.brotliCompressSync(input);
                pm.expect(compressed.length > 0).to.be.true;
                pm.expect(zlib.brotliDecompressSync(compressed).toString()).to.equal(input.toString());
                const fast = zlib.brotliCompressSync(input, {
                    params: {
                        [zlib.constants.BROTLI_PARAM_QUALITY]: 4,
                        [zlib.constants.BROTLI_PARAM_LGWIN]: 16,
                        [zlib.constants.BROTLI_PARAM_MODE]: zlib.constants.BROTLI_MODE_TEXT,
                    },
                });
                pm.expect(zlib.brotliDecompressSync(fast).toString()).to.equal(input.toString());
                const asyncCompressed = await new Promise((resolve, reject) => {
                    zlib.brotliCompress(
                        input,
                        { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 5 } },
                        (err, out) => (err ? reject(err) : resolve(out))
                    );
                });
                const asyncPlain = await new Promise((resolve, reject) => {
                    zlib.brotliDecompress(asyncCompressed, {}, (err, out) =>
                        err ? reject(err) : resolve(out)
                    );
                });
                pm.expect(asyncPlain.toString()).to.equal(input.toString());
                const collect = (stream) =>
                    new Promise((resolve, reject) => {
                        const chunks = [];
                        stream.on("data", (chunk) => chunks.push(Buffer.from(chunk)));
                        stream.on("end", () => resolve(Buffer.concat(chunks)));
                        stream.on("error", reject);
                    });
                const compressor = zlib.createBrotliCompress({
                    params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 5 },
                });
                const compressedPromise = collect(compressor);
                compressor.write(input.slice(0, 25));
                compressor.end(input.slice(25));
                const streamed = await compressedPromise;
                pm.expect(zlib.brotliDecompressSync(streamed).toString()).to.equal(input.toString());
                const decompressor = zlib.createBrotliDecompress();
                const plainPromise = collect(decompressor);
                decompressor.end(streamed);
                pm.expect((await plainPromise).toString()).to.equal(input.toString());
                let badError = "";
                try {
                    zlib.brotliDecompressSync(Buffer.from([0xff, 0xff, 0xff, 0xff]));
                } catch (e) {
                    badError = String(e.message || e);
                }
                pm.expect(badError.length > 0).to.be.true;
                let asyncBad = "";
                await new Promise((resolve) => {
                    zlib.brotliDecompress(Buffer.from([0xff, 0xff, 0xff]), (err) => {
                        asyncBad = err ? String(err.message || err) : "";
                        resolve();
                    });
                });
                pm.expect(asyncBad.length > 0).to.be.true;
                let qualityError = false;
                try {
                    zlib.brotliCompressSync(input, {
                        params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 12 },
                    });
                } catch (e) {
                    qualityError = true;
                }
                pm.expect(qualityError).to.be.true;
                pm.expect(zlib.constants.BROTLI_PARAM_QUALITY).to.equal(1);
                pm.expect(zlib.constants.BROTLI_MODE_TEXT).to.equal(1);
                pm.expect(zlib.constants.BROTLI_DEFAULT_QUALITY).to.equal(11);
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 7, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    fn generate_x509_test_cert() -> (String, String) {
        let mut params = rcgen::CertificateParams::new(vec![
            "example.com".to_string(),
            "*.example.com".to_string(),
        ])
        .expect("certificate params");
        params
            .distinguished_name
            .push(rcgen::DnType::CountryName, "US");
        params
            .distinguished_name
            .push(rcgen::DnType::OrganizationName, "Apilogue Test");
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "example.com");
        params
            .subject_alt_names
            .push(rcgen::SanType::IpAddress(std::net::IpAddr::V4(
                std::net::Ipv4Addr::new(127, 0, 0, 1),
            )));
        params.subject_alt_names.push(rcgen::SanType::Rfc822Name(
            "test@example.com".try_into().expect("ia5 email"),
        ));
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params.key_usages = vec![
            rcgen::KeyUsagePurpose::DigitalSignature,
            rcgen::KeyUsagePurpose::KeyEncipherment,
        ];
        let key = rcgen::KeyPair::generate().expect("key pair");
        let cert = params.self_signed(&key).expect("self signed cert");
        (cert.pem(), key.serialize_pem())
    }

    #[test]
    fn node_crypto_module_hashes_hmac_pbkdf2_and_random_work() {
        let (cert_pem, key_pem) = generate_x509_test_cert();
        let script = r#"
            const crypto = require("crypto");
            const nodeCrypto = require("node:crypto");
            const { Buffer } = require("buffer");
            const uuid = require("uuid");
            pm.test("createHash SHA-256 / MD5 / SHA-1 / Buffer / encodings", () => {
                pm.expect(nodeCrypto).to.equal(crypto);
                const h = crypto.createHash("sha256");
                pm.expect(h.update("a").update("bc").digest("hex"))
                    .to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(crypto.createHash("sha-256").update("abc").digest("base64"))
                    .to.equal("ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=");
                pm.expect(crypto.createHash("md5").update("abc").digest("hex"))
                    .to.equal("900150983cd24fb0d6963f7d28e17f72");
                pm.expect(crypto.createHash("sha1").update("abc").digest("hex"))
                    .to.equal("a9993e364706816aba3e25717850c26c9cd0d89d");
                const empty = crypto.createHash("sha256").digest();
                pm.expect(Buffer.isBuffer(empty)).to.be.true;
                pm.expect(empty.toString("hex"))
                    .to.equal("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
                pm.expect(crypto.createHash("sha256").update(Buffer.from("abc")).digest("hex"))
                    .to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(crypto.createHash("sha256").update("YWJj", "base64").digest("hex"))
                    .to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                pm.expect(crypto.createHash("sha3-256").update("abc").digest("hex"))
                    .to.equal("3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532");
                let error = "";
                try { crypto.createHash("sha256").update("a").digest("hex"); } catch (e) { error = String(e.message || e); }
                pm.expect(error).to.equal("");
                let unknown = "";
                try { crypto.createHash("nope"); } catch (e) { unknown = String(e.message || e); }
                pm.expect(unknown).to.include("不支持的摘要算法");
                let finalized = "";
                try {
                    const digest = crypto.createHash("sha256");
                    digest.update("a");
                    digest.digest("hex");
                    digest.digest("hex");
                } catch (e) { finalized = String(e.message || e); }
                pm.expect(finalized).to.include("只能调用一次");
            });
            pm.test("createHmac vectors and binary keys", () => {
                pm.expect(crypto.createHmac("sha256", "key")
                    .update("The quick brown fox jumps over the lazy dog")
                    .digest("hex"))
                    .to.equal("f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
                const key = Buffer.alloc(20, 0x0b);
                pm.expect(crypto.createHmac("sha1", key).update("Hi There").digest("hex"))
                    .to.equal("b617318655057264e28bc0b6fb378c8ef146be00");
                pm.expect(crypto.createHmac("sha-256", "key")
                    .update("The quick brown fox jumps over the lazy dog")
                    .digest("base64"))
                    .to.equal("97yD9DBThCSxMpjmqm+xQ+9NWaFJRhdZl0edvC0aPNg=");
            });
            pm.test("pbkdf2Sync RFC 6070 and PBKDF2-SHA256 vectors", () => {
                pm.expect(crypto.pbkdf2Sync("password", "salt", 1, 20, "sha1").toString("hex"))
                    .to.equal("0c60c80f961f0e71f3a9b524af6012062fe037a6");
                pm.expect(crypto.pbkdf2Sync("password", "salt", 2, 20, "sha-1").toString("hex"))
                    .to.equal("ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957");
                pm.expect(crypto.pbkdf2Sync("password", "salt", 1, 32, "sha256").toString("hex"))
                    .to.equal("120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
                pm.expect(crypto.pbkdf2Sync(Buffer.from("password"), Buffer.from("salt"), 1, 20, "sha1").toString("hex"))
                    .to.equal("0c60c80f961f0e71f3a9b524af6012062fe037a6");
            });
            pm.test("randomBytes, randomFillSync, randomUUID and timingSafeEqual", () => {
                const a = crypto.randomBytes(16);
                const b = crypto.randomBytes(16);
                pm.expect(Buffer.isBuffer(a)).to.be.true;
                pm.expect(a.length).to.equal(16);
                pm.expect(a.equals(b)).to.be.false;
                let callbackBuffer = null;
                const returned = crypto.randomBytes(4, (err, buf) => {
                    pm.expect(err).to.equal(null);
                    callbackBuffer = buf;
                });
                pm.expect(returned).to.equal(undefined);
                pm.expect(Buffer.isBuffer(callbackBuffer)).to.be.true;
                pm.expect(callbackBuffer.length).to.equal(4);
                const filled = Buffer.alloc(8);
                pm.expect(crypto.randomFillSync(filled, 2, 4)).to.equal(filled);
                pm.expect(filled.slice(0, 2).toString("hex")).to.equal("0000");
                const id = crypto.randomUUID();
                pm.expect(uuid.validate(id)).to.be.true;
                pm.expect(uuid.version(id)).to.equal(4);
                pm.expect(crypto.randomUUID()).to.not.equal(id);
                pm.expect(crypto.timingSafeEqual(Buffer.from("abc"), Buffer.from("abc"))).to.be.true;
                pm.expect(crypto.timingSafeEqual(Buffer.from("abc"), Buffer.from("abd"))).to.be.false;
                let lengthError = false;
                try { crypto.timingSafeEqual(Buffer.from("abc"), Buffer.from("ab")); } catch (e) { lengthError = true; }
                pm.expect(lengthError).to.be.true;
                pm.expect(crypto.getHashes()).to.include("sha256");
            });
            pm.test("createCipheriv and createDecipheriv AES / 3DES modes", () => {
                const key128 = Buffer.from("2b7e151628aed2a6abf7158809cf4f3c", "hex");
                const iv = Buffer.from("000102030405060708090a0b0c0d0e0f", "hex");
                const plainBlock = Buffer.from("6bc1bee22e409f96e93d7e117393172a", "hex");
                const cbc = crypto.createCipheriv("aes-128-cbc", key128, iv);
                pm.expect(cbc.setAutoPadding(false)).to.equal(cbc);
                const cbcOut = Buffer.concat([cbc.update(plainBlock), cbc.final()]);
                pm.expect(cbcOut.toString("hex")).to.equal("7649abac8119b246cee98e9b12e9197d");
                const cbcDec = crypto.createDecipheriv("aes-128-cbc", key128, iv);
                cbcDec.setAutoPadding(false);
                const cbcPlain = Buffer.concat([cbcDec.update(cbcOut), cbcDec.final()]);
                pm.expect(cbcPlain.toString("hex")).to.equal(plainBlock.toString("hex"));
                const ecb = crypto.createCipheriv("aes-128-ecb", key128, null);
                ecb.setAutoPadding(false);
                pm.expect(Buffer.concat([ecb.update(plainBlock), ecb.final()]).toString("hex"))
                    .to.equal("3ad77bb40d7a3660a89ecaf32466ef97");
                const key256 = Buffer.alloc(32, 0x11);
                const iv2 = Buffer.alloc(16, 0x22);
                const cipher = crypto.createCipheriv("aes-256-cbc", key256, iv2);
                let encrypted = cipher.update("hello ", "utf8", "hex");
                encrypted += cipher.update("crypto world", "utf8", "hex");
                encrypted += cipher.final("hex");
                const decipher = crypto.createDecipheriv("aes-256-cbc", key256, iv2);
                let decrypted = decipher.update(encrypted, "hex", "utf8");
                decrypted += decipher.final("utf8");
                pm.expect(decrypted).to.equal("hello crypto world");
                const ctrIv = Buffer.from("f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff", "hex");
                const ctr = crypto.createCipheriv("aes-128-ctr", key128, ctrIv);
                const ctrCipher = Buffer.concat([
                    ctr.update(plainBlock.slice(0, 5)),
                    ctr.update(plainBlock.slice(5)),
                    ctr.final(),
                ]);
                pm.expect(ctrCipher.toString("hex")).to.equal("874d6191b620e3261bef6864990db6ce");
                const ctrDec = crypto.createDecipheriv("aes-128-ctr", key128, ctrIv);
                const ctrPlain = Buffer.concat([
                    ctrDec.update(ctrCipher.slice(0, 7)),
                    ctrDec.update(ctrCipher.slice(7)),
                    ctrDec.final(),
                ]);
                pm.expect(ctrPlain.toString("hex")).to.equal(plainBlock.toString("hex"));
                const ofb = crypto.createCipheriv("aes-128-ofb", key128, iv);
                const ofbOut = Buffer.concat([
                    ofb.update(plainBlock.slice(0, 6)),
                    ofb.update(plainBlock.slice(6)),
                    ofb.final(),
                ]);
                pm.expect(ofbOut.toString("hex")).to.equal("3b3fd92eb72dad20333449f8e83cfb4a");
                const cfb = crypto.createCipheriv("aes-128-cfb", key128, iv);
                const cfbOut = Buffer.concat([
                    cfb.update(plainBlock.slice(0, 5)),
                    cfb.update(plainBlock.slice(5)),
                    cfb.final(),
                ]);
                pm.expect(cfbOut.toString("hex")).to.equal("3b3fd92eb72dad20333449f8e83cfb4a");
                const cfbDec = crypto.createDecipheriv("aes-128-cfb", key128, iv);
                pm.expect(Buffer.concat([cfbDec.update(cfbOut), cfbDec.final()]).toString("hex"))
                    .to.equal(plainBlock.toString("hex"));
                const desKey = Buffer.from("0123456789abcdeffedcba987654321089abcdef01234567", "hex");
                const desIv = Buffer.from("0102030405060708", "hex");
                const des = crypto.createCipheriv("des-ede3-cbc", desKey, desIv);
                const desOut = Buffer.concat([
                    des.update(Buffer.from("hello world 3des")),
                    des.final(),
                ]);
                pm.expect(desOut.toString("hex"))
                    .to.equal("73ac76f8feb4ad514e18fe09339dcbf1488faa6e9cc387d4");
                const desDec = crypto.createDecipheriv("des-ede3-cbc", desKey, desIv);
                pm.expect(Buffer.concat([desDec.update(desOut), desDec.final()]).toString())
                    .to.equal("hello world 3des");
                pm.expect(crypto.getCiphers()).to.include("aes-256-cbc");
                let shortKey = false;
                try { crypto.createCipheriv("aes-256-cbc", key128, iv); } catch (e) { shortKey = true; }
                pm.expect(shortKey).to.be.true;
                let badIv = false;
                try { crypto.createCipheriv("aes-128-cbc", key128, Buffer.alloc(8)); } catch (e) { badIv = true; }
                pm.expect(badIv).to.be.true;
                const gcmCipher = crypto.createCipheriv(
                    "aes-256-gcm",
                    Buffer.alloc(32),
                    Buffer.alloc(12)
                );
                pm.expect(typeof gcmCipher.getAuthTag).to.equal("function");
                let paddingErr = false;
                try {
                    const bad = crypto.createCipheriv("aes-128-cbc", key128, iv);
                    bad.setAutoPadding(false);
                    bad.update(Buffer.from("abc"));
                    bad.final();
                } catch (e) { paddingErr = true; }
                pm.expect(paddingErr).to.be.true;
            });
            pm.test("AES-GCM auth tag, AAD and authentication errors", () => {
                const key128 = Buffer.alloc(16, 0);
                const iv12 = Buffer.alloc(12, 0);
                const gcm = crypto.createCipheriv("aes-128-gcm", key128, iv12);
                const updateOut = gcm.update(Buffer.alloc(16, 0), "utf8", "hex");
                const finalOut = gcm.final("hex");
                pm.expect(updateOut).to.equal("");
                pm.expect(finalOut).to.equal("0388dace60b6a392f328c2b971b2fe78");
                const tag = gcm.getAuthTag();
                pm.expect(tag.toString("hex")).to.equal("ab6e47d42cec13bdf53a67b21257bddf");
                const key256 = Buffer.alloc(32, 0x42);
                const iv256 = Buffer.alloc(12, 0x24);
                const enc = crypto.createCipheriv("aes-256-gcm", key256, iv256);
                enc.setAAD(Buffer.from("header"));
                const encrypted = Buffer.concat([
                    enc.update("hello "),
                    enc.update("gcm"),
                    enc.final(),
                ]);
                const tag256 = enc.getAuthTag();
                const dec = crypto.createDecipheriv("aes-256-gcm", key256, iv256);
                dec.setAAD(Buffer.from("header"));
                dec.setAuthTag(tag256);
                const plain = Buffer.concat([
                    dec.update(encrypted.slice(0, 3)),
                    dec.update(encrypted.slice(3)),
                    dec.final(),
                ]);
                pm.expect(plain.toString()).to.equal("hello gcm");
                const bad = crypto.createDecipheriv("aes-256-gcm", key256, iv256);
                bad.setAAD(Buffer.from("header"));
                const badTag = Buffer.from(tag256);
                badTag.writeUInt8((badTag.readUInt8(0) ^ 1) & 0xff, 0);
                bad.setAuthTag(badTag);
                let authError = "";
                try {
                    bad.update(encrypted);
                    bad.final();
                } catch (e) { authError = String(e.message || e); }
                pm.expect(authError).to.include("GCM 认证失败");
                let noTag = false;
                try { crypto.createDecipheriv("aes-256-gcm", key256, iv256).final(); } catch (e) {
                    noTag = /setAuthTag/.test(String(e.message || e));
                }
                pm.expect(noTag).to.be.true;
                let wrongIv = false;
                try { crypto.createCipheriv("aes-128-gcm", key128, Buffer.alloc(16)); } catch (e) {
                    wrongIv = /12 字节/.test(String(e.message || e));
                }
                pm.expect(wrongIv).to.be.true;
                let unsupported = false;
                try { crypto.createCipheriv("aes-192-gcm", Buffer.alloc(24), iv12); } catch (e) {
                    unsupported = /不支持/.test(String(e.message || e));
                }
                pm.expect(unsupported).to.be.true;
                pm.expect(crypto.getCiphers()).to.include("aes-256-gcm");
            });
            pm.test("randomInt, randomFill, global crypto and subtle.digest", async () => {
                for (let i = 0; i < 20; i++) {
                    const value = crypto.randomInt(5, 10);
                    pm.expect(value >= 5 && value < 10).to.be.true;
                }
                let asyncValue = -1;
                const returned = crypto.randomInt(3, (err, value) => {
                    pm.expect(err).to.equal(null);
                    asyncValue = value;
                });
                pm.expect(returned).to.equal(undefined);
                await new Promise((resolve) => setTimeout(resolve, 0));
                pm.expect(asyncValue >= 0 && asyncValue < 3).to.be.true;
                let invalidRange = false;
                try { crypto.randomInt(5, 5); } catch (e) { invalidRange = true; }
                pm.expect(invalidRange).to.be.true;
                const filled = Buffer.alloc(4);
                const fillPromise = new Promise((resolve, reject) => {
                    crypto.randomFill(filled, 1, 2, (err, buf) =>
                        err ? reject(err) : resolve(buf)
                    );
                });
                const filledBuffer = await fillPromise;
                pm.expect(filledBuffer).to.equal(filled);
                pm.expect(filled.readUInt8(0)).to.equal(0);
                pm.expect(filled.readUInt8(3)).to.equal(0);
                pm.expect(globalThis.crypto).to.equal(crypto.webcrypto);
                const bytes = new Uint8Array(8);
                pm.expect(globalThis.crypto.getRandomValues(bytes)).to.equal(bytes);
                pm.expect(Array.from(bytes).every((b) => b >= 0 && b <= 255)).to.be.true;
                let tooLarge = false;
                try { globalThis.crypto.getRandomValues(new Uint8Array(65537)); } catch (e) {
                    tooLarge = true;
                }
                pm.expect(tooLarge).to.be.true;
                const digest = await globalThis.crypto.subtle.digest(
                    "SHA-256",
                    new TextEncoder().encode("abc")
                );
                pm.expect(Buffer.from(new Uint8Array(digest)).toString("hex"))
                    .to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                const digestObj = await globalThis.crypto.subtle.digest(
                    { name: "sha-256" },
                    Buffer.from("abc")
                );
                pm.expect(Buffer.from(new Uint8Array(digestObj)).toString("hex"))
                    .to.equal("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
                const generatedId = globalThis.crypto.randomUUID();
                pm.expect(uuid.validate(generatedId)).to.be.true;
            });
            pm.test("WebCrypto subtle AES-GCM and HMAC operations", async () => {
                const subtle = globalThis.crypto.subtle;
                const rawKey = Buffer.from("000102030405060708090a0b0c0d0e0f", "hex");
                const key = await subtle.importKey("raw", rawKey, { name: "AES-GCM" }, true, [
                    "encrypt",
                    "decrypt",
                ]);
                pm.expect(key.type).to.equal("secret");
                pm.expect(key.extractable).to.be.true;
                pm.expect(key.algorithm.name).to.equal("AES-GCM");
                pm.expect(key.algorithm.length).to.equal(128);
                const exported = await subtle.exportKey("raw", key);
                pm.expect(Buffer.from(new Uint8Array(exported)).toString("hex"))
                    .to.equal(rawKey.toString("hex"));
                const iv = Buffer.from("101112131415161718191a1b", "hex");
                const aad = new TextEncoder().encode("aad");
                const plaintext = new TextEncoder().encode("secret message");
                const ciphertext = await subtle.encrypt(
                    { name: "AES-GCM", iv, additionalData: aad },
                    key,
                    plaintext
                );
                pm.expect(new Uint8Array(ciphertext).length).to.equal(plaintext.length + 16);
                const decrypted = await subtle.decrypt(
                    { name: "AES-GCM", iv, additionalData: aad },
                    key,
                    ciphertext
                );
                pm.expect(new TextDecoder().decode(decrypted)).to.equal("secret message");
                let authError = false;
                try {
                    await subtle.decrypt(
                        { name: "AES-GCM", iv, additionalData: new TextEncoder().encode("bad") },
                        key,
                        ciphertext
                    );
                } catch (e) {
                    authError = /GCM 认证失败/.test(String(e.message || e));
                }
                pm.expect(authError).to.be.true;
                let usageError = false;
                try {
                    const decryptOnly = await subtle.importKey(
                        "raw",
                        rawKey,
                        "AES-GCM",
                        false,
                        ["decrypt"]
                    );
                    await subtle.encrypt({ name: "AES-GCM", iv }, decryptOnly, plaintext);
                } catch (e) {
                    usageError = /encrypt/.test(String(e.message || e));
                }
                pm.expect(usageError).to.be.true;
                const generated = await subtle.generateKey(
                    { name: "AES-GCM", length: 256 },
                    true,
                    ["encrypt", "decrypt"]
                );
                pm.expect(generated.algorithm.length).to.equal(256);
                const generatedCipher = await subtle.encrypt(
                    { name: "AES-GCM", iv },
                    generated,
                    plaintext
                );
                const generatedPlain = await subtle.decrypt(
                    { name: "AES-GCM", iv },
                    generated,
                    generatedCipher
                );
                pm.expect(new TextDecoder().decode(generatedPlain)).to.equal("secret message");
                let exportDenied = false;
                const hidden = await subtle.importKey("raw", rawKey, "AES-GCM", false, ["encrypt"]);
                try {
                    await subtle.exportKey("raw", hidden);
                } catch (e) {
                    exportDenied = true;
                }
                pm.expect(exportDenied).to.be.true;
                let unsupportedKey = false;
                try {
                    await subtle.importKey("raw", Buffer.alloc(24), "AES-GCM", true, ["encrypt"]);
                } catch (e) {
                    unsupportedKey = /AES-192-GCM/.test(String(e.message || e));
                }
                pm.expect(unsupportedKey).to.be.true;
                const hmacKey = await subtle.importKey(
                    "raw",
                    Buffer.from("key"),
                    { name: "HMAC", hash: "SHA-256" },
                    true,
                    ["sign", "verify"]
                );
                const hmacInput = new TextEncoder().encode(
                    "The quick brown fox jumps over the lazy dog"
                );
                const signature = await subtle.sign("HMAC", hmacKey, hmacInput);
                pm.expect(Buffer.from(new Uint8Array(signature)).toString("hex"))
                    .to.equal("f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
                pm.expect(await subtle.verify("HMAC", hmacKey, signature, hmacInput)).to.be.true;
                pm.expect(await subtle.verify(
                    "HMAC",
                    hmacKey,
                    signature,
                    new TextEncoder().encode("tampered")
                )).to.be.false;
                const generatedHmac = await subtle.generateKey(
                    { name: "HMAC", hash: { name: "SHA-256" } },
                    true,
                    ["sign", "verify"]
                );
                pm.expect(generatedHmac.algorithm.hash.name).to.equal("SHA-256");
            });
            pm.test("crypto.X509Certificate parses PEM/DER, fingerprints, SAN and checks", () => {
                const certPem = __X509_CERT_PEM__;
                const cert = new crypto.X509Certificate(certPem);
                pm.expect(cert.subject).to.include("CN=example.com");
                pm.expect(cert.subject).to.include("O=Apilogue Test");
                pm.expect(cert.subject).to.include("C=US");
                pm.expect(cert.issuer).to.equal(cert.subject);
                pm.expect(cert.ca).to.be.true;
                pm.expect(cert.keyUsage).to.include("Digital Signature");
                pm.expect(cert.keyUsage).to.include("Key Encipherment");
                pm.expect(cert.subjectAltName).to.include("DNS:example.com");
                pm.expect(cert.subjectAltName).to.include("DNS:*.example.com");
                pm.expect(cert.subjectAltName).to.include("IP Address:127.0.0.1");
                pm.expect(cert.subjectAltName).to.include("email:test@example.com");
                pm.expect(cert.serialNumber.length > 0).to.be.true;
                pm.expect(/^[0-9A-F]+$/.test(cert.serialNumber)).to.be.true;
                pm.expect(cert.fingerprint).to.match(/^[0-9A-F]{2}(:[0-9A-F]{2}){19}$/);
                pm.expect(cert.fingerprint256).to.match(/^[0-9A-F]{2}(:[0-9A-F]{2}){31}$/);
                pm.expect(cert.fingerprint512).to.match(/^[0-9A-F]{2}(:[0-9A-F]{2}){63}$/);
                pm.expect(cert.validFrom).to.include("GMT");
                pm.expect(cert.validFromDate instanceof Date).to.be.true;
                pm.expect(cert.validToDate.getTime() > cert.validFromDate.getTime()).to.be.true;
                const pem = cert.toString();
                pm.expect(pem).to.include("-----BEGIN CERTIFICATE-----");
                const fromPem = new crypto.X509Certificate(Buffer.from(pem));
                pm.expect(fromPem.fingerprint256).to.equal(cert.fingerprint256);
                const fromDer = new crypto.X509Certificate(cert.raw);
                pm.expect(fromDer.fingerprint256).to.equal(cert.fingerprint256);
                pm.expect(cert.checkHost("example.com")).to.equal("example.com");
                pm.expect(cert.checkHost("host.example.com")).to.equal("*.example.com");
                pm.expect(cert.checkHost("a.b.example.com")).to.equal(undefined);
                pm.expect(cert.checkHost("other.test")).to.equal(undefined);
                pm.expect(cert.checkIP("127.0.0.1")).to.equal("127.0.0.1");
                pm.expect(cert.checkIP("10.0.0.1")).to.equal(undefined);
                pm.expect(cert.checkEmail("TEST@example.com")).to.equal("test@example.com");
                pm.expect(cert.checkEmail("nope@example.com")).to.equal(undefined);
                pm.expect(cert.checkIssued(cert)).to.be.true;
                const other = new crypto.X509Certificate(cert.raw);
                pm.expect(other.checkIssued(cert)).to.be.true;
                const exported = cert.publicKey.export({ type: "spki", format: "pem" });
                pm.expect(exported).to.include("-----BEGIN PUBLIC KEY-----");
                pm.expect(
                    Buffer.isBuffer(cert.publicKey.export({ type: "spki", format: "der" }))
                ).to.be.true;
                pm.expect(cert.publicKey.asymmetricKeyType).to.equal("ec");
                const json = cert.toJSON();
                pm.expect(json.subject).to.equal(cert.subject);
                pm.expect(json.fingerprint256).to.equal(cert.fingerprint256);
                const legacy = cert.toLegacyObject();
                pm.expect(legacy.serial_number).to.equal(cert.serialNumber);
                let bad = "";
                try {
                    new crypto.X509Certificate("not a certificate");
                } catch (e) {
                    bad = String(e.message || e);
                }
                pm.expect(bad).to.include("X509");
            });
            pm.test("crypto asymmetric keys, sign/verify and X509 verify/checkPrivateKey", () => {
                const keyPem = __X509_KEY_PEM__;
                const cert = new crypto.X509Certificate(__X509_CERT_PEM__);
                pm.expect(cert.verify()).to.be.true;
                pm.expect(cert.verify(cert.publicKey)).to.be.true;
                pm.expect(cert.checkPrivateKey(keyPem)).to.be.true;
                const importedPrivate = crypto.createPrivateKey(keyPem);
                pm.expect(importedPrivate.type).to.equal("private");
                pm.expect(importedPrivate.asymmetricKeyType).to.equal("ec");
                const derivedPublic = crypto.createPublicKey(importedPrivate);
                pm.expect(derivedPublic.type).to.equal("public");
                pm.expect(derivedPublic.export({ type: "spki", format: "pem" })).to.equal(
                    cert.publicKey.export({ type: "spki", format: "pem" })
                );
                const ecGenerated = crypto.generateKeyPairSync("ec", {
                    namedCurve: "prime256v1",
                    publicKeyEncoding: { type: "spki", format: "pem" },
                    privateKeyEncoding: { type: "pkcs8", format: "pem" },
                });
                pm.expect(typeof ecGenerated.publicKey).to.equal("string");
                pm.expect(ecGenerated.publicKey).to.include("BEGIN PUBLIC KEY");
                pm.expect(ecGenerated.privateKey).to.include("BEGIN PRIVATE KEY");
                const ecPub = crypto.createPublicKey(ecGenerated.publicKey);
                const ecPriv = crypto.createPrivateKey(ecGenerated.privateKey);
                pm.expect(ecPub.asymmetricKeyType).to.equal("ec");
                pm.expect(ecPub.asymmetricKeyDetails.namedCurve).to.equal("prime256v1");
                const data = "message to sign";
                const sig = crypto.sign("sha256", data, ecPriv);
                pm.expect(Buffer.isBuffer(sig)).to.be.true;
                pm.expect(crypto.verify("sha256", data, ecPub, sig)).to.be.true;
                pm.expect(crypto.verify("sha256", "tampered", ecPub, sig)).to.be.false;
                pm.expect(cert.verify(ecPub)).to.be.false;
                const signer = crypto.createSign("sha256");
                signer.update("part1-");
                signer.update("part2", "utf8");
                const streamedSig = signer.sign(ecPriv, "base64");
                pm.expect(typeof streamedSig).to.equal("string");
                const verifier = crypto.createVerify("sha256");
                verifier.update("part1-");
                verifier.update("part2");
                pm.expect(verifier.verify(ecPub, streamedSig, "base64")).to.be.true;
                pm.expect(verifier.verify(ecPub, "AAAA")).to.be.false;
                let ecAlgError = "";
                try {
                    crypto.sign("sha384", data, ecPriv);
                } catch (e) {
                    ecAlgError = String(e.message || e);
                }
                pm.expect(ecAlgError).to.include("sha256");
                const p384 = crypto.generateKeyPairSync("ec", { namedCurve: "secp384r1" });
                pm.expect(p384.publicKey instanceof crypto.KeyObject).to.be.true;
                pm.expect(p384.privateKey.type).to.equal("private");
                pm.expect(p384.publicKey.asymmetricKeyDetails.namedCurve).to.equal("secp384r1");
                const p384Sig = crypto.sign("sha384", data, p384.privateKey);
                pm.expect(crypto.verify("sha384", data, p384.publicKey, p384Sig)).to.be.true;
                const ed = crypto.generateKeyPairSync("ed25519");
                pm.expect(ed.publicKey.asymmetricKeyType).to.equal("ed25519");
                const edSig = crypto.sign(null, Buffer.from("ed25519 data"), ed.privateKey);
                pm.expect(edSig.length).to.equal(64);
                pm.expect(crypto.verify(null, Buffer.from("ed25519 data"), ed.publicKey, edSig))
                    .to.be.true;
                pm.expect(crypto.verify(null, Buffer.from("other"), ed.publicKey, edSig)).to.be.false;
                const edPrivatePem = ed.privateKey.export({ type: "pkcs8", format: "pem" });
                const edPublicPem = ed.publicKey.export({ type: "spki", format: "pem" });
                pm.expect(edPrivatePem).to.include("BEGIN PRIVATE KEY");
                pm.expect(edPublicPem).to.include("BEGIN PUBLIC KEY");
                const edPriv2 = crypto.createPrivateKey({ key: edPrivatePem, format: "pem" });
                const edPub2 = crypto.createPublicKey(edPublicPem);
                const edSig2 = crypto.sign(null, "again", edPriv2);
                pm.expect(crypto.verify(null, "again", edPub2, edSig2)).to.be.true;
                const edSigner = crypto.createSign("ed25519");
                edSigner.update("ed25519 data");
                const edSig3 = edSigner.sign(edPriv2);
                pm.expect(edSig3.length).to.equal(64);
                const edVerifier = crypto.createVerify("ed25519");
                edVerifier.update("ed25519 data");
                pm.expect(edVerifier.verify(edPub2, edSig3)).to.be.true;
                let edAlgError = "";
                try {
                    crypto.sign("sha256", "x", edPriv2);
                } catch (e) {
                    edAlgError = String(e.message || e);
                }
                pm.expect(edAlgError).to.include("null");
                let badType = "";
                try {
                    crypto.generateKeyPairSync("rsa", { modulusLength: 2048 });
                } catch (e) {
                    badType = String(e.message || e);
                }
                pm.expect(badType).to.include("仅支持");
                const pubDer = ecPub.export({ type: "spki", format: "der" });
                pm.expect(Buffer.isBuffer(pubDer)).to.be.true;
                const ecPubCopy = crypto.createPublicKey(pubDer);
                pm.expect(ecPubCopy.equals(ecPub)).to.be.true;
                const ecKeyPairObj = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" });
                let pubAsPrivate = "";
                try {
                    crypto.createPrivateKey(ecKeyPairObj.publicKey);
                } catch (e) {
                    pubAsPrivate = String(e.message || e);
                }
                pm.expect(pubAsPrivate).to.include("私钥");
                let exportDenied = "";
                try {
                    ecKeyPairObj.privateKey.export({ type: "spki", format: "pem" });
                } catch (e) {
                    exportDenied = String(e.message || e);
                }
                pm.expect(exportDenied).to.include("pkcs8");
            });
            pm.test("crypto async generateKeyPair and sign callback", async () => {
                const pair = await new Promise((resolve, reject) => {
                    crypto.generateKeyPair("ed25519", (err, publicKey, privateKey) =>
                        err ? reject(err) : resolve({ publicKey, privateKey })
                    );
                });
                pm.expect(pair.publicKey.asymmetricKeyType).to.equal("ed25519");
                const signature = await new Promise((resolve, reject) => {
                    crypto.sign(null, "async", pair.privateKey, (err, sig) =>
                        err ? reject(err) : resolve(sig)
                    );
                });
                pm.expect(crypto.verify(null, "async", pair.publicKey, signature)).to.be.true;
                const ec = crypto.generateKeyPairSync("ec", {
                    namedCurve: "prime256v1",
                    publicKeyEncoding: { type: "spki", format: "der" },
                    privateKeyEncoding: { type: "pkcs8", format: "der" },
                });
                pm.expect(Buffer.isBuffer(ec.publicKey)).to.be.true;
                pm.expect(Buffer.isBuffer(ec.privateKey)).to.be.true;
                const ecSig = crypto.sign("sha256", "buf", crypto.createPrivateKey(ec.privateKey));
                pm.expect(
                    crypto.verify("sha256", "buf", crypto.createPublicKey(ec.publicKey), ecSig)
                ).to.be.true;
            });
            "#
            .replace("__X509_CERT_PEM__", &serde_json::to_string(&cert_pem).unwrap())
            .replace("__X509_KEY_PEM__", &serde_json::to_string(&key_pem).unwrap());
        let out = run_tests(&script);
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 11, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn web_url_and_node_url_compat_work() {
        let out = run_tests(
            r##"
            const url = require("url");
            pm.test("URL parses, resolves relative URLs and mutates components", () => {
                const u = new URL("https://user:pass@Example.com:8443/a/b?x=1&y=two+words#frag");
                pm.expect(u.protocol).to.equal("https:");
                pm.expect(u.username).to.equal("user");
                pm.expect(u.password).to.equal("pass");
                pm.expect(u.hostname).to.equal("example.com");
                pm.expect(u.port).to.equal("8443");
                pm.expect(u.host).to.equal("example.com:8443");
                pm.expect(u.origin).to.equal("https://example.com:8443");
                pm.expect(u.pathname).to.equal("/a/b");
                pm.expect(u.search).to.equal("?x=1&y=two+words");
                pm.expect(u.hash).to.equal("#frag");
                pm.expect(u.searchParams.get("y")).to.equal("two words");
                pm.expect(u.href).to.equal(
                    "https://user:pass@example.com:8443/a/b?x=1&y=two+words#frag"
                );
                u.pathname = "/new";
                u.searchParams.append("z", "3 4");
                pm.expect(u.search).to.equal("?x=1&y=two+words&z=3+4");
                u.searchParams.set("x", "9");
                pm.expect(u.searchParams.get("x")).to.equal("9");
                u.hash = "top";
                u.port = "";
                pm.expect(u.href).to.equal(
                    "https://user:pass@example.com/new?x=9&y=two+words&z=3+4#top"
                );
                const rel = new URL("../c?q=1", "https://example.com/a/b/d");
                pm.expect(rel.href).to.equal("https://example.com/a/c?q=1");
                pm.expect(new URL("/root", "https://example.com/a/b").href)
                    .to.equal("https://example.com/root");
                pm.expect(new URL("//cdn.example.com/x", "https://example.com/a").href)
                    .to.equal("https://cdn.example.com/x");
                pm.expect(new URL("?z=3", "https://example.com/a?x=1").href)
                    .to.equal("https://example.com/a?z=3");
                pm.expect(new URL("#h", "https://example.com/a?x=1").href)
                    .to.equal("https://example.com/a?x=1#h");
                pm.expect(URL.canParse("/a", "https://example.com")).to.be.true;
                pm.expect(URL.canParse("/a")).to.be.false;
                pm.expect(url.URL).to.equal(URL);
                pm.expect(url.URLSearchParams).to.equal(URLSearchParams);
            });
            pm.test("URLSearchParams handles init forms, mutations and encoding", () => {
                const p = new URLSearchParams("a=1&b=two+words&a=3");
                pm.expect(p.get("a")).to.equal("1");
                pm.expect(p.getAll("a")).to.eql(["1", "3"]);
                pm.expect(p.has("b")).to.be.true;
                pm.expect(p.get("b")).to.equal("two words");
                p.append("c", "x y");
                p.set("a", "9");
                p.delete("b");
                p.sort();
                pm.expect(p.toString()).to.equal("a=9&c=x+y");
                pm.expect(p.getAll("a")).to.eql(["9"]);
                pm.expect(p.get("missing")).to.equal(null);
                const p2 = new URLSearchParams([["k", "v"], ["k", "w"]]);
                pm.expect(p2.getAll("k")).to.eql(["v", "w"]);
                const p3 = new URLSearchParams({ q: "hello world", n: 2 });
                pm.expect(p3.toString()).to.equal("q=hello+world&n=2");
                const entries = [];
                let step;
                const iterator = p.entries();
                while (!(step = iterator.next()).done) entries.push(step.value);
                pm.expect(entries).to.eql([["a", "9"], ["c", "x y"]]);
                const keys = [];
                let keyStep;
                const keyIterator = p.keys();
                while (!(keyStep = keyIterator.next()).done) keys.push(keyStep.value);
                pm.expect(keys).to.eql(["a", "c"]);
                let visited = "";
                p.forEach((value, name) => { visited += name + "=" + value + ";"; });
                pm.expect(visited).to.equal("a=9;c=x y;");
                const copy = new URLSearchParams(p);
                pm.expect(copy.toString()).to.equal(p.toString());
            });
            pm.test("node url module legacy parse, format, resolve and file URLs", () => {
                const parsed = url.parse("https://user:pass@example.com:8443/p?x=1&x=2#h", true);
                pm.expect(parsed.protocol).to.equal("https:");
                pm.expect(parsed.slashes).to.be.true;
                pm.expect(parsed.auth).to.equal("user:pass");
                pm.expect(parsed.host).to.equal("example.com:8443");
                pm.expect(parsed.hostname).to.equal("example.com");
                pm.expect(parsed.port).to.equal("8443");
                pm.expect(parsed.pathname).to.equal("/p");
                pm.expect(parsed.search).to.equal("?x=1&x=2");
                pm.expect(parsed.query.x).to.eql(["1", "2"]);
                pm.expect(parsed.hash).to.equal("#h");
                const parsedNoQuery = url.parse("https://example.com/p?x=1");
                pm.expect(parsedNoQuery.query).to.equal("x=1");
                const relative = url.parse("/a/b?x=1");
                pm.expect(relative.pathname).to.equal("/a/b");
                pm.expect(relative.search).to.equal("?x=1");
                pm.expect(relative.protocol).to.equal(null);
                pm.expect(
                    url.format({
                        protocol: "https:",
                        hostname: "example.com",
                        port: "443",
                        pathname: "/a",
                        search: "?x=1",
                    })
                ).to.equal("https://example.com:443/a?x=1");
                pm.expect(
                    url.format({
                        protocol: "https:",
                        host: "example.com",
                        pathname: "/a",
                        query: { x: "1" },
                    })
                ).to.equal("https://example.com/a?x=1");
                pm.expect(url.resolve("https://example.com/a/b", "../c?q=1"))
                    .to.equal("https://example.com/c?q=1");
                pm.expect(url.pathToFileURL("/tmp/a b").href)
                    .to.equal("file:///tmp/a%20b");
                pm.expect(url.fileURLToPath("file:///tmp/a%20b")).to.equal("/tmp/a b");
            });
            "##,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn web_text_encoder_decoder_and_async_global_helpers_work() {
        let out = run_tests(
            r#"
            pm.test("TextEncoder / TextDecoder UTF-8, UTF-16LE, latin1 and BOM", () => {
                const encoder = new TextEncoder();
                const decoder = new TextDecoder();
                pm.expect(encoder.encoding).to.equal("utf-8");
                pm.expect(decoder.encoding).to.equal("utf-8");
                const bytes = encoder.encode("你好 A");
                pm.expect(bytes instanceof Uint8Array).to.be.true;
                pm.expect(Array.from(bytes)).to.eql([228, 189, 160, 229, 165, 189, 32, 65]);
                pm.expect(bytes.length).to.equal(8);
                pm.expect(decoder.decode(bytes)).to.equal("你好 A");
                const withBom = new Uint8Array([0xef, 0xbb, 0xbf, 0x61, 0x62]);
                pm.expect(decoder.decode(withBom)).to.equal("ab");
                pm.expect(new TextDecoder("utf-8", { ignoreBOM: true }).decode(withBom))
                    .to.equal("\ufeffab");
                const utf16 = new TextDecoder("utf-16le");
                pm.expect(utf16.decode(new Uint8Array([0x48, 0x00, 0x69, 0x00]))).to.equal("Hi");
                pm.expect(new TextDecoder("utf-16le").decode(new Uint8Array([0xff, 0xfe, 0x41, 0x00])))
                    .to.equal("A");
                pm.expect(new TextDecoder("windows-1252").decode(new Uint8Array([0x80, 0x41])))
                    .to.equal("\u20acA");
                pm.expect(new TextDecoder("latin1").encoding).to.equal("windows-1252");
                pm.expect(decoder.decode(new ArrayBuffer(0))).to.equal("");
                pm.expect(decoder.decode(encoder.encode("")).length).to.equal(0);
                const encoderFromBuffer = encoder.encode(Buffer.from("ok").toString("utf8"));
                pm.expect(decoder.decode(encoderFromBuffer)).to.equal("ok");
                let bad = "";
                try { new TextDecoder("nope"); } catch (e) { bad = String(e.message || e); }
                pm.expect(bad).to.include("不支持的编码");
            });
            pm.test("global, setImmediate, clearImmediate and queueMicrotask", async () => {
                pm.expect(global).to.equal(globalThis);
                pm.expect(typeof setImmediate).to.equal("function");
                pm.expect(typeof clearImmediate).to.equal("function");
                pm.expect(typeof queueMicrotask).to.equal("function");
                let order = "";
                const cancelled = setImmediate(() => { order += "cancelled;"; });
                clearImmediate(cancelled);
                queueMicrotask(() => { order += "micro;"; });
                await new Promise((resolve) => {
                    setImmediate(() => {
                        order += "immediate;";
                        resolve();
                    });
                });
                pm.expect(order).to.equal("micro;immediate;");
            });
            "#,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 2, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn node_util_events_os_and_string_decoder_modules_work() {
        let host = node_host_info();
        assert!(matches!(
            host["platform"].as_str(),
            Some("win32" | "linux" | "darwin")
        ));
        assert!(!host["arch"].as_str().unwrap_or_default().is_empty());
        assert!(host["pid"].as_u64().unwrap_or(0) > 0);
        assert!(host["cwd"].is_string());
        assert_eq!(
            host["eol"].as_str(),
            Some(if cfg!(windows) { "\r\n" } else { "\n" })
        );
        let out = run_tests(
            r##"
            const util = require("util");
            const events = require("events");
            const os = require("os");
            const stringDecoder = require("string_decoder");
            const stream = require("stream");
            pm.test("util format, inspect, isDeepStrictEqual, promisify, inherits", async () => {
                pm.expect(util.format("hello %s %d %i %f %%", "world", "42", 3.9, "1.5"))
                    .to.equal("hello world 42 3 1.5 %");
                pm.expect(util.format("json %j", { a: 1 })).to.equal('json {"a":1}');
                pm.expect(util.format("obj %o", { a: [1, 2] }))
                    .to.equal("obj { a: [ 1, 2 ] }");
                pm.expect(util.format("extra", 1, "two", { a: 1 }))
                    .to.equal("extra 1 two { a: 1 }");
                pm.expect(util.format("no args %s")).to.equal("no args %s");
                const circular = { name: "x" };
                circular.self = circular;
                const inspected = util.inspect(circular);
                pm.expect(inspected).to.include("name: 'x'");
                pm.expect(inspected).to.include("[Circular]");
                pm.expect(util.inspect(Buffer.from("ab"))).to.equal("<Buffer 6162>");
                pm.expect(util.inspect({ a: { b: { c: { d: 1 } } } }, { depth: 1 }))
                    .to.include("[Object]");
                pm.expect(util.isDeepStrictEqual({ a: [1, 2] }, { a: [1, 2] })).to.be.true;
                pm.expect(util.isDeepStrictEqual({ a: 1 }, { a: "1" })).to.be.false;
                const promisified = util.promisify((a, b, cb) => cb(null, a + b));
                pm.expect(await promisified(2, 3)).to.equal(5);
                const failing = util.promisify((cb) => cb(new Error("bad")));
                let errMsg = "";
                try { await failing(); } catch (e) { errMsg = String(e.message || e); }
                pm.expect(errMsg).to.include("bad");
                function Parent() {}
                Parent.prototype.kind = () => "parent";
                function Child() {}
                util.inherits(Child, Parent);
                const child = new Child();
                pm.expect(child.kind()).to.equal("parent");
                pm.expect(child instanceof Parent).to.be.true;
                pm.expect(Child.super_).to.equal(Parent);
                const deprecated = util.deprecate((x) => x * 2, "deprecated fn");
                pm.expect(deprecated(4)).to.equal(8);
                let badPromisify = false;
                try { util.promisify(123); } catch (e) { badPromisify = true; }
                pm.expect(badPromisify).to.be.true;
            });
            pm.test("EventEmitter subscribe, emit, once, remove and events.once", async () => {
                const EventEmitter = events.EventEmitter;
                pm.expect(require("node:events")).to.equal(EventEmitter);
                const emitter = new EventEmitter();
                pm.expect(emitter.setMaxListeners(20)).to.equal(emitter);
                pm.expect(emitter.getMaxListeners()).to.equal(20);
                const seen = [];
                const onEvent = (a, b) => seen.push("a:" + a + ":" + b);
                emitter.on("event", onEvent);
                emitter.once("event", (a) => seen.push("once:" + a));
                emitter.prependListener("event", () => seen.push("pre"));
                pm.expect(emitter.listenerCount("event")).to.equal(3);
                pm.expect(emitter.eventNames()).to.eql(["event"]);
                pm.expect(emitter.emit("event", 1, 2)).to.be.true;
                pm.expect(seen).to.eql(["pre", "a:1:2", "once:1"]);
                pm.expect(emitter.listenerCount("event")).to.equal(2);
                emitter.emit("event", 3, 4);
                pm.expect(seen).to.eql(["pre", "a:1:2", "once:1", "pre", "a:3:4"]);
                pm.expect(emitter.listeners("event")[1]).to.equal(onEvent);
                pm.expect(emitter.rawListeners("event").length).to.equal(2);
                emitter.off("event", onEvent);
                pm.expect(emitter.listenerCount("event")).to.equal(1);
                pm.expect(emitter.removeAllListeners()).to.equal(emitter);
                pm.expect(emitter.emit("event", 9)).to.be.false;
                pm.expect(emitter.eventNames()).to.eql([]);
                let errorCaught = "";
                try { emitter.emit("error", new Error("boom")); } catch (e) { errorCaught = String(e.message || e); }
                pm.expect(errorCaught).to.include("boom");
                const ready = events.once(emitter, "ready");
                pm.expect(emitter.emit("ready", "ok", 42)).to.be.true;
                pm.expect(await ready).to.eql(["ok", 42]);
                const failing = events.once(emitter, "done");
                pm.expect(emitter.emit("error", new Error("no"))).to.be.true;
                let onceError = "";
                try { await failing; } catch (e) { onceError = String(e.message || e); }
                pm.expect(onceError).to.include("no");
                const emitter2 = new (require("events"))();
                let received = 0;
                emitter2.on("x", (value) => { received = value; });
                emitter2.emit("x", 7);
                pm.expect(received).to.equal(7);
            });
            pm.test("os exposes host platform, arch, eol and dirs", () => {
                const expected = JSON.parse(globalThis.__apilogueHostInfo);
                pm.expect(require("node:os")).to.equal(os);
                pm.expect(os.platform()).to.equal(expected.platform);
                pm.expect(os.arch()).to.equal(expected.arch);
                pm.expect(os.type()).to.equal(expected.type);
                pm.expect(os.endianness()).to.equal(expected.endianness);
                pm.expect(os.EOL).to.equal(expected.eol);
                pm.expect(os.tmpdir()).to.equal(expected.tmpdir);
                pm.expect(os.homedir()).to.equal(expected.homedir);
                pm.expect(os.hostname()).to.equal(expected.hostname);
                pm.expect(os.devNull).to.equal(expected.platform === "win32" ? "\\\\.\\nul" : "/dev/null");
                pm.expect(["win32", "linux", "darwin"].includes(os.platform())).to.be.true;
            });
            pm.test("string_decoder streams utf8, utf16le, base64 and hex", () => {
                const { StringDecoder } = stringDecoder;
                pm.expect(require("node:string_decoder").StringDecoder).to.equal(StringDecoder);
                const dec = new StringDecoder("utf8");
                const bytes = Buffer.from("你好世界");
                let text = dec.write(bytes.slice(0, 1));
                pm.expect(text).to.equal("");
                text += dec.write(bytes.slice(1, 4));
                pm.expect(text).to.equal("你");
                text += dec.write(bytes.slice(4, 8));
                pm.expect(text).to.equal("你好");
                text += dec.write(bytes.slice(8));
                text += dec.end();
                pm.expect(text).to.equal("你好世界");
                const emoji = new StringDecoder("utf-8");
                const emojiBytes = Buffer.from("😀!");
                pm.expect(emoji.write(emojiBytes.slice(0, 2))).to.equal("");
                pm.expect(emoji.write(emojiBytes.slice(2, 4))).to.equal("😀");
                pm.expect(emoji.end(emojiBytes.slice(4))).to.equal("!");
                const truncated = new StringDecoder("utf8");
                pm.expect(truncated.write(Buffer.from([0xe4, 0xbd]))).to.equal("");
                pm.expect(truncated.end()).to.equal("\ufffd");
                const utf16 = new StringDecoder("utf16le");
                pm.expect(utf16.write(Buffer.from([0x48, 0x00, 0x69]))).to.equal("H");
                pm.expect(utf16.end(Buffer.from([0x00]))).to.equal("i");
                const base64 = new StringDecoder("base64");
                pm.expect(base64.write(Buffer.from([1, 2]))).to.equal("");
                pm.expect(base64.write(Buffer.from([3, 4]))).to.equal("AQID");
                pm.expect(base64.end()).to.equal("BA==");
                const hex = new StringDecoder("hex");
                pm.expect(hex.write(Buffer.from([0x0a, 0xff]))).to.equal("0aff");
                const latin = new StringDecoder("latin1");
                pm.expect(latin.end(Buffer.from([0x41, 0xe9]))).to.equal("Aé");
                let invalid = false;
                try { new StringDecoder("nope"); } catch (e) { invalid = /不支持的编码/.test(String(e.message || e)); }
                pm.expect(invalid).to.be.true;
            });
            pm.test("process global and require('process') compatibility", async () => {
                const proc = globalThis.process;
                pm.expect(require("process")).to.equal(proc);
                pm.expect(require("node:process")).to.equal(proc);
                const expected = JSON.parse(globalThis.__apilogueHostInfo);
                pm.expect(proc.platform).to.equal(expected.platform);
                pm.expect(proc.arch).to.equal(expected.arch);
                pm.expect(proc.pid).to.equal(expected.pid);
                pm.expect(proc.cwd()).to.equal(expected.cwd);
                pm.expect(typeof proc.version).to.equal("string");
                pm.expect(typeof proc.versions.node).to.equal("string");
                pm.expect(Array.isArray(proc.argv)).to.be.true;
                proc.env.APILOGUE_TEST = "ok";
                pm.expect(proc.env.APILOGUE_TEST).to.equal("ok");
                let order = "";
                proc.nextTick(() => { order += "tick;"; });
                Promise.resolve().then(() => { order += "promise;"; });
                await new Promise((resolve) => proc.nextTick(resolve));
                pm.expect(order).to.equal("tick;promise;");
                const started = proc.hrtime();
                const diff = proc.hrtime(started);
                pm.expect(Array.isArray(started)).to.be.true;
                pm.expect(started.length).to.equal(2);
                pm.expect(diff[0] >= 0 && diff[1] >= 0).to.be.true;
                pm.expect(proc.uptime() >= 0).to.be.true;
                pm.expect(proc.stdout.isTTY).to.be.false;
                pm.expect(proc.stdout.write("stdout line\n")).to.be.true;
                pm.expect(proc.stderr.write(Buffer.from("stderr line\n"))).to.be.true;
                let exitCode = "";
                try { proc.exit(7); } catch (e) { exitCode = String(e.code); }
                pm.expect(exitCode).to.equal("7");
                let tickError = false;
                try { proc.nextTick(123); } catch (e) { tickError = true; }
                pm.expect(tickError).to.be.true;
            });
            pm.test("stream Readable, Writable, PassThrough, Transform, pipeline and finished", async () => {
                const {
                    Readable,
                    Writable,
                    PassThrough,
                    Transform,
                    pipeline,
                    finished,
                } = stream;
                const collected = [];
                await new Promise((resolve) => {
                    const readable = Readable.from(["a", "b", "c"]);
                    readable.on("data", (chunk) => collected.push(chunk.toString()));
                    readable.on("end", resolve);
                });
                pm.expect(collected.join("")).to.equal("abc");
                const seen = [];
                const writable = new Writable({
                    write(chunk, encoding, callback) {
                        seen.push(chunk.toString());
                        callback();
                    },
                });
                const pass = new PassThrough();
                pass.pipe(writable);
                pass.write("hello ");
                pass.end("world");
                pm.expect(seen.join("")).to.equal("hello world");
                const upper = new Transform({
                    transform(chunk, encoding, callback) {
                        callback(null, chunk.toString().toUpperCase());
                    },
                });
                const upperOut = [];
                upper.on("data", (chunk) => upperOut.push(chunk.toString()));
                upper.write("hi");
                upper.end("!");
                pm.expect(upperOut.join("")).to.equal("HI!");
                const src = Readable.from(["x", "y"]);
                const dst = new PassThrough();
                const piped = [];
                dst.on("data", (chunk) => piped.push(chunk.toString()));
                const finishedPromise = new Promise((resolve, reject) => {
                    finished(dst, (err) => (err ? reject(err) : resolve()));
                });
                pipeline(src, dst, () => {});
                await finishedPromise;
                pm.expect(piped.join("")).to.equal("xy");
                pm.expect(require("stream/promises")).to.equal(stream.promises);
                pm.expect(require("node:stream").Readable).to.equal(Readable);
                const pauseRead = Readable.from(["p", "q"]);
                pm.expect(pauseRead.isPaused()).to.be.false;
                pauseRead.pause();
                pm.expect(pauseRead.isPaused()).to.be.true;
                pauseRead.resume();
                const errors = [];
                const bad = new Writable({
                    write(chunk, encoding, callback) {
                        callback(new Error("boom"));
                    },
                });
                bad.on("error", (err) => errors.push(String(err.message || err)));
                bad.write("oops");
                pm.expect(errors.join(";")).to.include("boom");
            });
            "##,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.tests.len(), 6, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
        assert!(out.logs.iter().any(|log| log.message == "stdout line"));
        assert!(out
            .logs
            .iter()
            .any(|log| log.level == "error" && log.message == "stderr line"));
    }

    #[test]
    fn cheerio_module_parses_html_and_queries_with_css_selectors() {
        let out = run_tests(
            r##"
            const cheerio = require("cheerio");
            const $ = cheerio.load('<div id="app"><h1 class="title">Hello <b>World</b></h1><ul><li class="item" data-id="1">One</li><li class="item active" data-id="2">Two</li><li class="item" data-id="3">Three</li></ul><a href="/next?x=1&amp;y=2">Next</a></div>');
            pm.test("text and selectors", () => {
                pm.expect($("h1").text()).to.equal("Hello World");
                pm.expect($("ul > li.item").length).to.equal(3);
                pm.expect($("li.item.active").attr("data-id")).to.equal("2");
                pm.expect($("li:first").text()).to.equal("One");
                pm.expect($("li:eq(1)").text()).to.equal("Two");
                pm.expect($("li:last").text()).to.equal("Three");
                pm.expect($("li:contains(Three)").attr("data-id")).to.equal("3");
                pm.expect($("li:nth-child(2)").text()).to.equal("Two");
                pm.expect($("a[href^='/next']").attr("href")).to.equal("/next?x=1&y=2");
                pm.expect($("li:lt(2)").map((i, el) => $(el).text()).get().join(",")).to.equal("One,Two");
                pm.expect($("li[data-id='2'], a").length).to.equal(2);
            });
            pm.test("traversal", () => {
                const texts = [];
                $("li.item").each((i, el) => texts.push($(el).text()));
                pm.expect(texts.join(",")).to.equal("One,Two,Three");
                const mapped = $("li").map((i, el) => $(el).attr("data-id")).get();
                pm.expect(mapped.join("-")).to.equal("1-2-3");
                pm.expect($("li").first().text()).to.equal("One");
                pm.expect($("li").eq(-1).text()).to.equal("Three");
                pm.expect($("li").filter(".active").text()).to.equal("Two");
                pm.expect($("h1 b").parent().attr("class")).to.equal("title");
                pm.expect($("h1").parent().attr("id")).to.equal("app");
                pm.expect($("li.active").prev().text()).to.equal("One");
                pm.expect($("li.active").next().text()).to.equal("Three");
                pm.expect($("li.active").hasClass("item")).to.equal(true);
                pm.expect($("h1").html()).to.equal("Hello <b>World</b>");
                pm.expect($("a").closest("#app").attr("id")).to.equal("app");
                pm.expect($("li").not(".active").length).to.equal(2);
                pm.expect($("ul").find("li.active").is(".item")).to.equal(true);
            });
            pm.test("mutation and fragment", () => {
                $("li").eq(0).attr("data-id", "9").addClass("done");
                pm.expect($("li").first().attr("data-id")).to.equal("9");
                pm.expect($("li").first().hasClass("done")).to.equal(true);
                pm.expect($("ul li.done").length).to.equal(1);
                pm.expect($.text()).to.include("Two");
                pm.expect($.html()).to.include('<div id="app">');
                const frag = $('<p class="x">Hi <em>there</em></p>');
                pm.expect(frag.length).to.equal(1);
                pm.expect(frag.text()).to.equal("Hi there");
            });
            "##,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn xml2js_module_parses_builds_and_reports_errors() {
        let out = run_tests(
            r#"
            const xml2js = require("xml2js");
            const xml = '<?xml version="1.0"?><root id="1"><item>One</item><item>Two</item><meta><![CDATA[a < b]]></meta></root>';
            let parsed = null;
            xml2js.parseString(xml, (err, res) => { parsed = { err: err, res: res }; });
            pm.test("callback parse", () => {
                pm.expect(parsed.err).to.be.null;
                const root = parsed.res.root;
                pm.expect(root.$.id).to.equal("1");
                pm.expect(root.item.length).to.equal(2);
                pm.expect(root.item[0]).to.equal("One");
                pm.expect(root.meta[0]).to.equal("a < b");
            });
            pm.test("options", () => {
                const r = xml2js.parseString(xml, { explicitArray: false, mergeAttrs: true });
                pm.expect(r.root.id).to.equal("1");
                pm.expect(r.root.item.join(",")).to.equal("One,Two");
                const plain = xml2js.parseString("<a> hi </a>", { explicitRoot: false, trim: true });
                pm.expect(plain).to.equal("hi");
            });
            pm.test("errors", () => {
                let e = null;
                xml2js.parseString("<a><b></a>", (err) => { e = err; });
                pm.expect(e).to.not.equal(null);
                pm.expect(String(e.message)).to.include("Invalid XML");
                let e2 = null;
                xml2js.parseString("<a><b></a>", (err) => { e2 = err; });
                pm.expect(e2).to.not.equal(null);
            });
            pm.test("builder", () => {
                const builder = new xml2js.Builder({ headless: true });
                const built = builder.buildObject({ root: { $: { id: "7" }, item: ["One", "Two"], meta: "a & b" } });
                pm.expect(built).to.include('<root id="7">');
                pm.expect(built).to.include("<item>One</item><item>Two</item>");
                pm.expect(built).to.include("<meta>a &amp; b</meta>");
                const withHead = new xml2js.Builder().buildObject({ root: "x" });
                pm.expect(withHead).to.include("<?xml version=");
            });
            let asyncResult = null;
            xml2js.parseStringPromise("<a><b>1</b></a>").then((r) => { asyncResult = r.a.b[0]; });
            "#,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 4, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn ajv_and_tv4_validate_json_schema_subsets() {
        let out = run_tests(
            r##"
            const Ajv = require("ajv");
            const tv4 = require("tv4");
            const schema = {
                type: "object",
                required: ["user", "items"],
                additionalProperties: false,
                properties: {
                    user: { $ref: "#/$defs/user" },
                    items: { type: "array", minItems: 1, uniqueItems: true, items: { type: "integer", minimum: 1 } },
                    status: { enum: ["active", "disabled"] },
                    email: { type: "string", format: "email" }
                },
                $defs: {
                    user: { type: "object", required: ["name"], properties: { name: { type: "string", minLength: 2 }, age: { type: "integer", maximum: 150 } } }
                }
            };
            const ajv = new Ajv();
            const validate = ajv.compile(schema);
            pm.test("ajv valid", () => {
                const ok = validate({ user: { name: "Ada", age: 30 }, items: [1, 2], status: "active", email: "ada@example.com" });
                pm.expect(ok).to.equal(true);
                pm.expect(validate.errors).to.be.null;
            });
            pm.test("ajv invalid", () => {
                const ok = validate({ user: { name: "A" }, items: [1, 1], status: "unknown", extra: true });
                pm.expect(ok).to.equal(false);
                const errs = validate.errors || [];
                pm.expect(errs.some((e) => e.keyword === "additionalProperties")).to.equal(true);
                pm.expect(errs.some((e) => e.keyword === "enum")).to.equal(true);
                pm.expect(errs.some((e) => e.keyword === "uniqueItems")).to.equal(true);
                pm.expect(errs.some((e) => e.keyword === "minLength")).to.equal(true);
                pm.expect(errs.some((e) => e.instancePath === "/user/name")).to.equal(true);
                pm.expect(ajv.errorsText(errs)).to.include("must");
                pm.expect(validate({ user: { name: "Ada" } })).to.equal(false);
                pm.expect((validate.errors || []).some((e) => e.keyword === "required" && e.params.missingProperty === "items")).to.equal(true);
            });
            pm.test("ajv formats and api", () => {
                ajv.addFormat("even-len", (s) => String(s).length % 2 === 0);
                pm.expect(ajv.validate({ type: "string", format: "even-len" }, "abcd")).to.equal(true);
                pm.expect(ajv.validate({ type: "string", format: "even-len" }, "abc")).to.equal(false);
                pm.expect(ajv.errors[0].keyword).to.equal("format");
                pm.expect(ajv.validate({ type: "string", format: "email" }, "not-an-email")).to.equal(false);
                pm.expect(ajv.validate({ type: "array", items: [{ type: "string" }, { type: "integer" }], additionalItems: false }, ["a", 1])).to.equal(true);
                pm.expect(ajv.validate({ type: "array", items: [{ type: "string" }], additionalItems: false }, ["a", "b"])).to.equal(false);
                pm.expect(ajv.validate({ allOf: [{ minimum: 1 }, { maximum: 3 }] }, 2)).to.equal(true);
                pm.expect(ajv.validate({ anyOf: [{ type: "string" }, { minimum: 10 }] }, 5)).to.equal(false);
                pm.expect(ajv.validate({ oneOf: [{ type: "string" }, { type: "number" }] }, "x")).to.equal(true);
                pm.expect(ajv.validate({ oneOf: [{ type: "string" }, { type: "number" }] }, true)).to.equal(false);
                pm.expect(ajv.validate({ not: { type: "string" } }, 5)).to.equal(true);
                pm.expect(ajv.validate({ not: { type: "string" } }, "x")).to.equal(false);
                pm.expect(ajv.validate({ type: "object", patternProperties: { "^x-": { type: "integer" } } }, { "x-a": 1, b: "ok" })).to.equal(true);
                pm.expect(ajv.validate({ type: "object", patternProperties: { "^x-": { type: "integer" } } }, { "x-a": "no" })).to.equal(false);
                ajv.addKeyword("even", { validate: (sch, data) => !sch || data % 2 === 0 });
                pm.expect(ajv.validate({ type: "integer", even: true }, 4)).to.equal(true);
                pm.expect(ajv.validate({ type: "integer", even: true }, 3)).to.equal(false);
            });
            pm.test("tv4", () => {
                pm.expect(tv4.validate({ user: { name: "Ada", age: 20 }, items: [3] }, schema)).to.equal(true);
                pm.expect(tv4.error).to.be.null;
                pm.expect(tv4.validate({ user: { name: "A" } }, schema)).to.equal(false);
                pm.expect(tv4.error).to.not.equal(null);
                const multi = tv4.validateMultiple({ user: { name: "Ada" }, items: [] }, schema);
                pm.expect(multi.valid).to.equal(false);
                pm.expect(multi.errors.length).to.be.above(0);
                pm.expect(typeof multi.errors[0].dataPath).to.equal("string");
                const res = tv4.validateResult({ user: { name: "Ada" }, items: [1] }, schema);
                pm.expect(res.valid).to.equal(true);
                pm.expect(res.error).to.be.null;
            });
            "##,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 4, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
    }

    #[test]
    fn legacy_postman_syntax_sets_variables_and_collects_tests() {
        let out = run_tests(
            r#"
            var jsonData = { id: 7, role: "admin" };
            postman.setEnvironmentVariable("token", jsonData.id);
            postman.setGlobalVariable("legacy_flag", true);
            tests["Status code is 201"] = responseCode.code === 201;
            tests["Body has id"] = JSON.parse(responseBody).id === "usr_1";
            tests["Fails on purpose"] = responseCode.code === 200;
            tests["Function style check"] = function () { return responseCode.name === "Created"; };
            "#,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 4, "{:?}", out.tests);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        assert!(out.tests[1].passed, "{:?}", out.tests[1].error);
        assert!(!out.tests[2].passed);
        assert!(
            out.tests[2].error.as_deref().unwrap_or("").contains("false"),
            "{:?}",
            out.tests[2].error
        );
        assert!(out.tests[3].passed, "{:?}", out.tests[3].error);
        assert!(out.mutations.iter().any(|m| {
            m.scope == "environment" && m.key == "token" && m.value.as_deref() == Some("7")
        }));
        assert!(out.mutations.iter().any(|m| {
            m.scope == "globals" && m.key == "legacy_flag" && m.value.as_deref() == Some("true")
        }));
    }

    #[test]
    fn legacy_postman_environment_proxy_and_response_helpers_work() {
        let response = ScriptResponse {
            code: 201,
            status: "Created".into(),
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("X-Request-Id".into(), "req_1".into()),
                ("Set-Cookie".into(), "sid=abc123; Path=/; HttpOnly".into()),
            ],
            body: "{\"ok\":true}".into(),
            response_time_ms: 12,
            response_size: 11,
        };
        let out = run_script(
            r#"
            environment.tenant = "acme-two";
            globals.region = "us-west";
            delete environment.token;
            postman.setNextRequest("next-request");
            tests["proxy mutations"] =
                environment.tenant === "acme-two" &&
                postman.getEnvironmentVariable("tenant") === "acme-two" &&
                globals.region === "us-west" &&
                postman.getGlobalVariable("region") === "us-west";
            tests["response helpers"] =
                postman.getResponseHeader("x-request-id") === "req_1" &&
                postman.getResponseCookie("sid").value === "abc123" &&
                responseHeaders.indexOf("X-Request-Id: req_1") >= 0 &&
                responseTime === 12 &&
                request.method === "POST";
            tests["env object export"] = environment.toObject().tenant === "acme-two";
            "#,
            ScriptPhase::Tests,
            &req(),
            Some(&response),
            &vars(),
            3000,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        for test in &out.tests {
            assert!(test.passed, "{} failed: {:?}", test.name, test.error);
        }
        assert!(out.mutations.iter().any(|m| {
            m.scope == "environment" && m.key == "tenant" && m.value.as_deref() == Some("acme-two")
        }));
        assert!(out.mutations.iter().any(|m| {
            m.scope == "environment" && m.key == "token" && m.value.is_none()
        }));
        assert!(out.mutations.iter().any(|m| {
            m.scope == "globals" && m.key == "region" && m.value.as_deref() == Some("us-west")
        }));
    }

    #[test]
    fn pm_test_skip_and_failure_line_numbers_are_collected() {
        let out = run_script(
            "pm.test('ok', () => { pm.expect(1).to.equal(1); });\n\
             pm.test.skip('skipped', () => { throw new Error('never'); });\n\
             pm.test('fails', () => {\n\
               pm.expect(1).to.equal(2);\n\
             });\n",
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &vars(),
            3000,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(out.tests.len(), 3, "{:?}", out.tests);
        assert!(out.tests[0].passed && !out.tests[0].skipped);
        assert_eq!(out.tests[0].line, None);
        assert!(out.tests[1].passed && out.tests[1].skipped);
        assert_eq!(out.tests[1].error, None);
        assert_eq!(out.tests[1].line, None);
        assert!(!out.tests[2].passed && !out.tests[2].skipped);
        assert_eq!(out.tests[2].error.as_deref(), Some("期望 1 等于 2"));
        assert_eq!(out.tests[2].line, Some(4), "{:?}", out.tests[2]);

        // Uncaught error stacks are normalized back to user script lines.
        let top = run_script(
            "pm.expect(1).to.equal(2);\n",
            ScriptPhase::Tests,
            &req(),
            Some(&resp()),
            &vars(),
            3000,
        );
        let err = top.error.expect("uncaught error");
        assert!(err.contains("期望 1 等于 2"), "{err}");
        assert!(err.contains("(eval_script:1:"), "{err}");
        assert!(!err.contains("5000"), "{err}");
    }

    #[test]
    fn execution_flow_control_records_next_request_and_skip() {
        let out = run_script(
            r#"pm.execution.setNextRequest("  登录  ");"#,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert_eq!(
            out.next_request,
            Some(NextRequestDirective::Name("登录".into()))
        );
        assert!(!out.skip_request);

        let out = run_script(
            r#"pm.execution.setNextRequest(null);"#,
            ScriptPhase::Tests,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert_eq!(out.next_request, Some(NextRequestDirective::Stop));
        assert!(!out.skip_request);

        let out = run_script(
            r#"postman.setNextRequest("按ID的请求");"#,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert_eq!(
            out.next_request,
            Some(NextRequestDirective::Name("按ID的请求".into()))
        );

        let out = run_script(
            r#"pm.execution.skipRequest();"#,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
        assert!(out.skip_request);
        assert_eq!(out.next_request, None);

        let out = run_script(
            r#"pm.test("no flow", () => { pm.expect(1).to.equal(1); });"#,
            ScriptPhase::Tests,
            &req(),
            None,
            &vars(),
            3000,
        );
        assert_eq!(out.next_request, None);
        assert!(!out.skip_request);
    }

    #[test]
    fn pm_send_request_blocks_dangerous_url_schemes() {
        let out = run_tests(
            r#"
            let fileErr = "";
            let dataErr = "";
            try { await pm.sendRequest("file:///etc/passwd"); } catch (e) { fileErr = String(e); }
            try { await pm.sendRequest("data:text/plain,hello"); } catch (e) { dataErr = String(e); }
            pm.test("blocks file and data schemes", () => {
                pm.expect(fileErr).to.include("危险协议");
                pm.expect(fileErr).to.include("file://");
                pm.expect(fileErr).to.include("仅允许 http / https");
                pm.expect(dataErr).to.include("危险协议");
                pm.expect(dataErr).to.include("data://");
                pm.expect(dataErr).to.include("仅允许 http / https");
            });
            "#,
        );
        assert!(out.error.is_none(), "error={:?}", out.error);
        assert!(out.tests.iter().all(|t| t.passed), "tests={:?}", out.tests);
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

    #[test]
    fn pm_send_request_reuses_cookie_jar_and_returns_updated_jar() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut seen = Vec::new();
            let responses = [
                "HTTP/1.1 200 OK\r\nSet-Cookie: sid=abc; Path=/\r\nSet-Cookie: pref=dark; Max-Age=3600; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string(),
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    "{\"ok\":true}".len(),
                    "{\"ok\":true}"
                ),
            ];
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                seen.push(String::from_utf8_lossy(&buf[..n]).to_string());
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
            seen
        });
        let theme = apilogue_core::Cookie {
            name: "theme".into(),
            value: "light".into(),
            domain: "127.0.0.1".into(),
            host_only: true,
            path: "/".into(),
            expires_at: None,
            secure: false,
            http_only: false,
            same_site: None,
            created_at: 1,
        };
        let options = ScriptOptions {
            cookie_jar: Some(vec![theme]),
            send_request_timeout_ms: 3_000,
            memory_limit_bytes: 0,
        };
        let script = format!(
            r#"
            const first = await pm.sendRequest("http://{addr}/login");
            const second = await pm.sendRequest({{
                url: "http://{addr}/me",
                headers: {{ Cookie: "manual=1; theme=manual" }},
            }});
            pm.test("sendRequest jar", () => {{
                pm.expect(first.code).to.equal(200);
                pm.expect(second.code).to.equal(200);
                pm.expect(second.json().ok).to.be.true;
            }});
            "#,
            addr = addr
        );
        let out = run_script_with_options(
            &script,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            5_000,
            &options,
        );
        let seen = handle.join().unwrap();
        assert!(out.error.is_none(), "error={:?}", out.error);
        assert!(out.tests.iter().all(|t| t.passed), "tests={:?}", out.tests);
        let first = seen[0].to_lowercase();
        assert!(first.contains("cookie: theme=light"), "first={}", seen[0]);
        let second = seen[1].to_lowercase();
        assert!(second.contains("manual=1"), "second={}", seen[1]);
        assert!(second.contains("theme=manual"), "second={}", seen[1]);
        assert!(second.contains("sid=abc"), "second={}", seen[1]);
        assert!(second.contains("pref=dark"), "second={}", seen[1]);
        assert!(!second.contains("theme=light"), "second={}", seen[1]);
        let jar = out.cookie_jar.expect("jar returned");
        assert_eq!(jar.len(), 3);
        assert!(jar
            .iter()
            .any(|cookie| cookie.name == "sid" && cookie.value == "abc"));
        let pref = jar
            .iter()
            .find(|cookie| cookie.name == "pref")
            .expect("pref cookie");
        assert!(pref.expires_at.is_some());
        assert!(jar
            .iter()
            .any(|cookie| cookie.name == "theme" && cookie.value == "light"));
    }

    #[test]
    fn pm_send_request_applies_redirect_hop_set_cookie() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            // Hop 1: 302 with Set-Cookie + Location.
            let (mut first, _) = listener.accept().unwrap();
            let mut buf = [0u8; 2048];
            let _ = first.read(&mut buf);
            let response = b"HTTP/1.1 302 Found\r\nLocation: /next\r\nSet-Cookie: sid=hop-cookie; Path=/\r\nSet-Cookie: theme=dark; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = first.write_all(response);
            let _ = first.flush();
            drop(first);
            // Hop 2: capture headers and return JSON.
            let (mut second, _) = listener.accept().unwrap();
            let n = second.read(&mut buf).unwrap_or(0);
            let seen = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = "{\"ok\":true}";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = second.write_all(response.as_bytes());
            let _ = second.flush();
            seen
        });
        let script = format!(
            r#"
            pm.sendRequest("http://{addr}/start", (err, res) => {{
                pm.test("redirect hop cookie", () => {{
                    pm.expect(err).to.be.null;
                    pm.expect(res.code).to.equal(200);
                    pm.expect(res.json().ok).to.be.true;
                }});
            }});
            "#,
            addr = addr
        );
        let out = run_tests(&script);
        let seen = handle.join().unwrap().to_ascii_lowercase();
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
        let cookie_line = seen
            .lines()
            .find(|line| line.starts_with("cookie:"))
            .unwrap_or("");
        assert!(cookie_line.contains("sid=hop-cookie"), "{seen}");
        assert!(cookie_line.contains("theme=dark"), "{seen}");
        assert!(!seen.contains("authorization:"), "{seen}");
    }

    #[test]
    fn pm_send_request_uses_configured_timeout() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            thread::sleep(Duration::from_millis(500));
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nlate",
            );
            let _ = stream.flush();
        });
        let script = format!(
            r#"
            let message = "";
            try {{
                await pm.sendRequest("http://{addr}/slow");
            }} catch (e) {{
                message = String(e && e.message ? e.message : e);
            }}
            pm.test("timeout reported", () => {{
                pm.expect(message.length).to.be.above(0);
            }});
            "#,
            addr = addr
        );
        let options = ScriptOptions {
            cookie_jar: None,
            send_request_timeout_ms: 100,
            memory_limit_bytes: 0,
        };
        let out = run_script_with_options(
            &script,
            ScriptPhase::PreRequest,
            &req(),
            None,
            &vars(),
            3_000,
            &options,
        );
        handle.join().unwrap();
        assert!(out.error.is_none(), "error={:?}", out.error);
        assert!(out.tests[0].passed, "{:?}", out.tests[0].error);
    }

    #[test]
    fn pm_cookies_api_exposes_response_cookies() {
        let mut response = resp();
        response.headers.push((
            "Set-Cookie".into(),
            "sid=abc123; Path=/; HttpOnly".into(),
        ));
        response
            .headers
            .push(("Set-Cookie".into(), "theme=dark; Max-Age=60".into()));
        let out = run_script(
            r#"
            pm.test("pm.cookies api", () => {
                pm.expect(pm.cookies.has("sid")).to.be.true;
                pm.expect(pm.cookies.has("nope")).to.be.false;
                pm.expect(pm.cookies.get("sid")).to.equal("abc123");
                pm.expect(pm.cookies.get("theme")).to.equal("dark");
                pm.expect(pm.cookies.get("nope")).to.be.undefined;
                pm.expect(pm.cookies.toObject()).to.eql({ sid: "abc123", theme: "dark" });
            });
            "#,
            ScriptPhase::Tests,
            &req(),
            Some(&response),
            &vars(),
            5_000,
        );
        assert!(out.error.is_none(), "error={:?}", out.error);
        assert!(out.tests.iter().all(|t| t.passed), "tests={:?}", out.tests);
        assert!(out.cookie_jar.is_none());
    }

    #[test]
    fn script_debugger_pauses_on_breakpoint_steps_and_inspects_variables() {
        use std::sync::mpsc;
        let script = "const a = 1;\nconst b = a + 2;\nconsole.log(b);\n";
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (eval_tx, _eval_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_script_with_debug(
                script,
                ScriptPhase::PreRequest,
                &req(),
                None,
                &vars(),
                5_000,
                &ScriptOptions::default(),
                DebugOptions {
                    breakpoints: vec![2],
                    conditions: BTreeMap::new(),
                    stop_on_entry: false,
                    commands: cmd_rx,
                    events: evt_tx,
                    eval_events: eval_tx,
                },
            )
        });
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("breakpoint pause");
        assert_eq!(pause.line, 2);
        assert!(pause
            .variables
            .iter()
            .any(|v| v.scope == "script" && v.name == "a" && v.value == "1"));
        cmd_tx.send(DebugCommand::Step).unwrap();
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("step pause");
        assert_eq!(pause.line, 3);
        assert!(pause
            .variables
            .iter()
            .any(|v| v.scope == "script" && v.name == "b" && v.value == "3"));
        cmd_tx.send(DebugCommand::Continue).unwrap();
        let outcome = handle.join().unwrap();
        assert!(outcome.error.is_none(), "error={:?}", outcome.error);
        assert!(!outcome.debug_stopped);
        assert!(outcome.logs.iter().any(|l| l.message == "3"));
    }

    #[test]
    fn script_debugger_conditional_breakpoint_skips_false_hits() {
        use std::sync::mpsc;
        let script = "let i = 0;\nwhile (i < 3) {\n  i += 1;\n}\nconsole.log(i);\n";
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (eval_tx, _eval_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_script_with_debug(
                script,
                ScriptPhase::PreRequest,
                &req(),
                None,
                &vars(),
                5_000,
                &ScriptOptions::default(),
                DebugOptions {
                    breakpoints: vec![3],
                    conditions: BTreeMap::from([(3, "i === 2".to_string())]),
                    stop_on_entry: false,
                    commands: cmd_rx,
                    events: evt_tx,
                    eval_events: eval_tx,
                },
            )
        });
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("conditional breakpoint pause");
        assert_eq!(pause.line, 3);
        assert!(pause
            .variables
            .iter()
            .any(|v| v.scope == "script" && v.name == "i" && v.value == "2"));
        cmd_tx.send(DebugCommand::Continue).unwrap();
        let outcome = handle.join().unwrap();
        assert!(outcome.error.is_none(), "error={:?}", outcome.error);
        assert!(outcome.logs.iter().any(|l| l.message == "3"));
        assert!(evt_rx.try_recv().is_err());
    }

    #[test]
    fn script_debugger_stops_cleanly_and_marks_debug_stopped() {
        use std::sync::mpsc;
        let script = "console.log('first');\nconsole.log('second');\nconsole.log('third');\n";
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (eval_tx, _eval_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_script_with_debug(
                script,
                ScriptPhase::PreRequest,
                &req(),
                None,
                &vars(),
                5_000,
                &ScriptOptions::default(),
                DebugOptions {
                    breakpoints: Vec::new(),
                    conditions: BTreeMap::new(),
                    stop_on_entry: true,
                    commands: cmd_rx,
                    events: evt_tx,
                    eval_events: eval_tx,
                },
            )
        });
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("entry pause");
        assert_eq!(pause.line, 1);
        cmd_tx.send(DebugCommand::Stop).unwrap();
        let outcome = handle.join().unwrap();
        assert!(outcome.debug_stopped);
        assert!(outcome.error.is_none(), "error={:?}", outcome.error);
        assert!(!outcome.logs.iter().any(|l| l.message == "third"));
    }

    #[test]
    fn script_debugger_evaluates_expression_while_paused() {
        use std::sync::mpsc;
        let script = "const a = 2;\nconst b = a * 3;\nconsole.log(b);\n";
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (eval_tx, eval_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_script_with_debug(
                script,
                ScriptPhase::PreRequest,
                &req(),
                None,
                &vars(),
                5_000,
                &ScriptOptions::default(),
                DebugOptions {
                    breakpoints: vec![3],
                    conditions: BTreeMap::new(),
                    stop_on_entry: false,
                    commands: cmd_rx,
                    events: evt_tx,
                    eval_events: eval_tx,
                },
            )
        });
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("breakpoint pause");
        assert_eq!(pause.line, 3);
        cmd_tx
            .send(DebugCommand::Evaluate {
                id: 7,
                expression: "a + b".into(),
            })
            .unwrap();
        let result = eval_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("eval result");
        assert_eq!(result.id, 7);
        assert_eq!(result.expression, "a + b");
        assert!(result.ok, "{result:?}");
        assert_eq!(result.value, "8");
        cmd_tx
            .send(DebugCommand::Evaluate {
                id: 8,
                expression: "missingName".into(),
            })
            .unwrap();
        let result = eval_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("eval error result");
        assert_eq!(result.id, 8);
        assert!(!result.ok);
        assert!(result.value.contains("missingName"), "{result:?}");
        cmd_tx
            .send(DebugCommand::Evaluate {
                id: 9,
                expression: "hit + '/' + hitCount".into(),
            })
            .unwrap();
        let result = eval_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("eval hit count result");
        assert_eq!(result.id, 9);
        assert!(result.ok, "{result:?}");
        assert_eq!(result.value, "1/1");
        cmd_tx
            .send(DebugCommand::Evaluate {
                id: 10,
                expression: "const sum = a + b; return sum;".into(),
            })
            .unwrap();
        let result = eval_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("eval statement result");
        assert_eq!(result.id, 10);
        assert!(result.ok, "{result:?}");
        assert_eq!(result.value, "8");
        cmd_tx.send(DebugCommand::Continue).unwrap();
        let outcome = handle.join().unwrap();
        assert!(outcome.error.is_none(), "error={:?}", outcome.error);
        assert!(outcome.logs.iter().any(|l| l.message == "6"));
    }

    #[test]
    fn script_debugger_condition_can_use_hit_count() {
        use std::sync::mpsc;
        let script = "let total = 0;\nfor (let i = 0; i < 3; i++) {\n  total += i;\n}\nconsole.log(total);\n";
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (evt_tx, evt_rx) = mpsc::channel();
        let (eval_tx, _eval_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            run_script_with_debug(
                script,
                ScriptPhase::PreRequest,
                &req(),
                None,
                &vars(),
                5_000,
                &ScriptOptions::default(),
                DebugOptions {
                    breakpoints: vec![3],
                    conditions: BTreeMap::from([(
                        3,
                        "if (hit === 3) { return true; } return false;".to_string(),
                    )]),
                    stop_on_entry: false,
                    commands: cmd_rx,
                    events: evt_tx,
                    eval_events: eval_tx,
                },
            )
        });
        let pause = evt_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("third loop iteration pause");
        assert_eq!(pause.line, 3);
        cmd_tx.send(DebugCommand::Continue).unwrap();
        assert!(evt_rx.recv_timeout(Duration::from_millis(300)).is_err());
        let outcome = handle.join().unwrap();
        assert!(outcome.error.is_none(), "error={:?}", outcome.error);
        assert!(outcome.logs.iter().any(|entry| entry.message == "3"));
    }
}
