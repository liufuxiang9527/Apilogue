//! apilogue-cli 集成测试：启动真实二进制、写入临时状态文件，并用本地
//! `TcpListener` mock HTTP 服务验证运行结果、报告与退出码。

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use apilogue_storage::{
    AppStateData, AuthData, CollectionData, EnvironmentData, FolderData, RequestData, VariableData,
    save_state,
};

const BIN: &str = env!("CARGO_BIN_EXE_apilogue-cli");

/* ---------------------------------- 临时目录 ---------------------------------- */

fn temp_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let serial = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "apilogue-cli-test-{}-{label}-{serial}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录失败");
    dir
}

/* ---------------------------------- 测试数据 ---------------------------------- */

fn var(key: &str, value: &str) -> VariableData {
    VariableData {
        key: key.to_string(),
        value: value.to_string(),
        description: String::new(),
        secret: false,
        enabled: true,
        initial_value: None,
    }
}

fn request(id: &str, name: &str, method: &str, url: &str) -> RequestData {
    RequestData {
        id: id.to_string(),
        name: name.to_string(),
        method: method.to_string(),
        url: url.to_string(),
        ..Default::default()
    }
}

fn collection(id: &str, name: &str, requests: Vec<RequestData>) -> CollectionData {
    CollectionData {
        id: id.to_string(),
        name: name.to_string(),
        requests,
        ..Default::default()
    }
}

fn environment(id: &str, name: &str, variables: Vec<VariableData>) -> EnvironmentData {
    EnvironmentData {
        id: id.to_string(),
        name: name.to_string(),
        variables,
    }
}

fn state_with(
    active_environment: &str,
    environments: Vec<EnvironmentData>,
    collections: Vec<CollectionData>,
) -> AppStateData {
    AppStateData {
        active_environment: active_environment.to_string(),
        environments,
        collections,
        ..Default::default()
    }
}

fn write_state(dir: &Path, state: &AppStateData) {
    save_state(dir, state).expect("写入状态文件失败");
}

/* ---------------------------------- mock 服务 ---------------------------------- */

#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    /// 请求目标（路径 + 查询串）。
    target: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl RecordedRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or(&self.target)
    }
}

struct MockResponse {
    status: u16,
    content_type: &'static str,
    body: String,
    extra_headers: Vec<(String, String)>,
}

impl MockResponse {
    fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.to_string(),
            extra_headers: Vec::new(),
        }
    }

    fn header(mut self, name: &str, value: &str) -> Self {
        self.extra_headers
            .push((name.to_string(), value.to_string()));
        self
    }
}

struct MockServer {
    addr: SocketAddr,
    hits: Arc<Mutex<Vec<RecordedRequest>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&RecordedRequest, usize) -> MockResponse + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("绑定 mock 服务失败");
        listener.set_nonblocking(true).expect("设置非阻塞失败");
        let addr = listener.local_addr().expect("获取监听地址失败");
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_thread = hits.clone();
        let stop_thread = stop.clone();
        let handle = thread::spawn(move || {
            let mut hit_count = 0usize;
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Windows 上 accept 出来的套接字可能继承监听套接字的非阻塞模式，
                        // 这里显式切回阻塞模式，避免请求字节尚未到达时读取失败。
                        let _ = stream.set_nonblocking(false);
                        if let Some(request) = read_request(&stream) {
                            let response = handler(&request, hit_count);
                            hit_count += 1;
                            let _ = write_response(stream, &response);
                            hits_thread.lock().unwrap().push(request);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            hits,
            stop,
            handle: Some(handle),
        }
    }

    fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn hits(&self) -> Vec<RecordedRequest> {
        self.hits.lock().unwrap().clone()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn read_request(mut stream: &TcpStream) -> Option<RecordedRequest> {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .ok()?;
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subslice(&buffer, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buffer.len() > 1_000_000 {
            return None;
        }
    }
    let header_text = String::from_utf8_lossy(&buffer[..header_end - 4]).to_string();
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_string();
            let value = value.trim().to_string();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().unwrap_or(0);
            }
            headers.push((name, value));
        }
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(RecordedRequest {
        method,
        target,
        headers,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

fn write_response(mut stream: TcpStream, response: &MockResponse) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    };
    let body = response.body.as_bytes();
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason,
        response.content_type,
        body.len()
    );
    for (name, value) in &response.extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/* ---------------------------------- 进程辅助 ---------------------------------- */

fn run_cli(args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(BIN);
    command.args(args);
    // 清除可能影响测试确定性的环境变量（数据目录、base_url 覆盖、系统代理）。
    for key in [
        "APILOGUE_DATA_DIR",
        "APILOGUE_BASE_URL",
        "APILOGUE_LANG",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "NO_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
        "no_proxy",
    ] {
        command.env_remove(key);
    }
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.output().expect("启动 apilogue-cli 失败")
}

fn stdout_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr_of(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn code_of(output: &Output) -> i32 {
    output.status.code().unwrap_or(-1)
}

fn read_json(path: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(path).expect("读取 JSON 报告失败");
    serde_json::from_str(&text).expect("JSON 报告不是合法 JSON")
}

/* ---------------------------------- 测试用例 ---------------------------------- */

#[test]
fn help_version_and_list_output() {
    let help = run_cli(&["--help"], &[]);
    assert_eq!(code_of(&help), 0);
    let text = stdout_of(&help);
    for needle in [
        "run",
        "--report-json",
        "--report-junit",
        "list",
        "--data-dir",
        "退出码",
        "0  全部请求通过",
        "1  存在失败的请求",
        "2  用法或配置错误",
    ] {
        assert!(text.contains(needle), "帮助缺少「{needle}」：\n{text}");
    }

    let run_help = run_cli(&["run", "--help"], &[]);
    assert_eq!(code_of(&run_help), 0);
    assert!(stdout_of(&run_help).contains("--collection"));

    let version = run_cli(&["--version"], &[]);
    assert_eq!(code_of(&version), 0);
    assert_eq!(
        stdout_of(&version).trim(),
        format!("apilogue-cli {}", env!("CARGO_PKG_VERSION"))
    );

    let dir = temp_dir("list");
    let state = state_with(
        "env-dev",
        vec![
            environment("env-dev", "开发", vec![]),
            environment("env-prod", "生产", vec![]),
        ],
        vec![
            collection(
                "col-users",
                "用户服务",
                vec![
                    request("r1", "获取用户", "get", "http://example.com/users"),
                    request("r2", "创建用户", "POST", "http://example.com/users"),
                ],
            ),
            collection(
                "col-orders",
                "订单服务",
                vec![request("r3", "订单列表", "GET", "http://example.com/orders")],
            ),
        ],
    );
    write_state(&dir, &state);

    let data_dir = dir.to_str().unwrap();
    let list = run_cli(&["list", "--data-dir", data_dir], &[]);
    assert_eq!(code_of(&list), 0, "stderr: {}", stderr_of(&list));
    let out = stdout_of(&list);
    for needle in [
        "用户服务",
        "col-users",
        "2 个请求",
        "获取用户",
        "GET",
        "创建用户",
        "POST",
        "订单服务",
        "订单列表",
        "开发",
        "env-dev",
        "生产",
        "env-prod",
    ] {
        assert!(out.contains(needle), "list 输出缺少「{needle}」：\n{out}");
    }

    // `--key=value` 写法
    let inline = format!("--data-dir={data_dir}");
    let list_inline = run_cli(&["list", &inline], &[]);
    assert_eq!(code_of(&list_inline), 0);
    assert!(stdout_of(&list_inline).contains("订单服务"));

    // 英文帮助与列表输出（--lang / --lang= / APILOGUE_LANG），且 CLI 参数优先于环境变量。
    let en_help = run_cli(&["--lang", "en-US", "--help"], &[]);
    assert_eq!(code_of(&en_help), 0);
    let en_help_text = stdout_of(&en_help);
    for needle in [
        "Usage:",
        "run options:",
        "--lang <zh-CN|en-US>",
        "Exit codes:",
        "0  All requests passed",
        "1  One or more requests failed",
        "2  Usage or configuration error",
    ] {
        assert!(
            en_help_text.contains(needle),
            "英文帮助缺少「{needle}」：\n{en_help_text}"
        );
    }
    assert!(!en_help_text.contains("退出码"));

    let en_list = run_cli(&["--lang=en-US", "list", "--data-dir", data_dir], &[]);
    assert_eq!(code_of(&en_list), 0, "stderr: {}", stderr_of(&en_list));
    let en_list_out = stdout_of(&en_list);
    for needle in [
        "Data directory:",
        "Collections (2):",
        "2 request(s)",
        "Environments (2):",
        "(active)",
    ] {
        assert!(
            en_list_out.contains(needle),
            "英文 list 输出缺少「{needle}」：\n{en_list_out}"
        );
    }
    assert!(!en_list_out.contains("个请求"));

    let env_list = run_cli(
        &["list", "--data-dir", data_dir],
        &[("APILOGUE_LANG", "en-US")],
    );
    assert_eq!(code_of(&env_list), 0);
    assert!(stdout_of(&env_list).contains("Collections (2):"));

    let override_list = run_cli(
        &["--lang", "zh-CN", "list", "--data-dir", data_dir],
        &[("APILOGUE_LANG", "en-US")],
    );
    assert_eq!(code_of(&override_list), 0);
    assert!(stdout_of(&override_list).contains("2 个请求"));

    let bad_lang = run_cli(
        &["--lang", "fr-FR", "--help"],
        &[("APILOGUE_LANG", "en-US")],
    );
    assert_eq!(code_of(&bad_lang), 2);
    let bad_lang_err = stderr_of(&bad_lang);
    assert!(bad_lang_err.contains("Invalid value"), "{bad_lang_err}");
    assert!(bad_lang_err.contains("fr-FR"), "{bad_lang_err}");
}

#[test]
fn run_success_with_prerequest_tests_auth_and_reports() {
    let mock = MockServer::start(|req, _| match req.path() {
        "/a" => MockResponse::json(200, r#"{"ok":true}"#),
        "/b" => MockResponse::json(200, r#"{"created":true}"#),
        _ => MockResponse::json(404, r#"{"error":"not found"}"#),
    });

    let dir = temp_dir("success");
    let environments = vec![environment(
        "env-local",
        "本地环境",
        vec![var("tenant", "acme-labs")],
    )];

    let mut col = collection("col-users", "用户服务", vec![]);
    col.auth = AuthData {
        kind: "bearer".into(),
        token: "{{token}}".into(),
        ..Default::default()
    };
    col.pre_request_script = "pm.environment.set('token', 'abc');".into();

    let mut first = request("req-a", "获取数据", "GET", "{{base_url}}/a");
    first.headers_text =
        "X-Tenant-Id: {{tenant}}\n# 注释行\n\n这一行没有冒号".into();
    first.auth.kind = "inherit".into();

    let mut second = request("req-b", "创建数据", "POST", "{{base_url}}/b");
    second.auth.kind = "inherit".into();
    second.body_mode = "raw".into();
    second.body_text = r#"{"name":"demo","tenant":"{{tenant}}"}"#.into();
    second.test_script = "pm.test('Status code is 200', function () { pm.response.to.have.status(200); });\npm.test('JSON 响应字段', function () { pm.expect(pm.response.json().created).to.eql(true); });".into();
    col.requests = vec![first, second];
    write_state(&dir, &state_with("env-local", environments, vec![col]));

    let data_dir = dir.to_str().unwrap();
    let json_path = dir.join("report.json");
    let junit_path = dir.join("report.xml");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-users",
            "--report-json",
            json_path.to_str().unwrap(),
            "--report-junit",
            junit_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    assert!(out.contains("[迭代 1] GET 获取数据 → 200"), "{out}");
    assert!(out.contains("[迭代 1] POST 创建数据 → 200"), "{out}");
    assert!(out.contains("总计 2 · 通过 2 · 失败 0"), "{out}");
    assert!(out.contains("断言 2/2"), "{out}");

    let hits = mock.hits();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].method, "GET");
    assert_eq!(hits[0].path(), "/a");
    assert_eq!(hits[0].header("x-tenant-id"), Some("acme-labs"));
    assert_eq!(hits[0].header("authorization"), Some("Bearer abc"));
    assert_eq!(hits[1].method, "POST");
    assert_eq!(hits[1].path(), "/b");
    assert_eq!(hits[1].header("authorization"), Some("Bearer abc"));
    assert!(
        hits[1]
            .header("content-type")
            .unwrap_or("")
            .starts_with("application/json"),
        "content-type 未自动补 application/json"
    );
    assert_eq!(hits[1].body, r#"{"name":"demo","tenant":"acme-labs"}"#);

    let report = read_json(&json_path);
    assert_eq!(report["app"], "apilogue-cli");
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["collection"], "用户服务");
    assert_eq!(report["environment"], "本地环境");
    assert_eq!(report["iterations"], 1);
    assert_eq!(report["summary"]["total"], 2);
    assert_eq!(report["summary"]["passed"], 2);
    assert_eq!(report["summary"]["failed"], 0);
    assert_eq!(report["summary"]["assertions_total"], 2);
    assert_eq!(report["summary"]["assertions_passed"], 2);
    assert!(report["summary"]["avg_elapsed_ms"].is_u64());

    let results = report["results"].as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["iteration"], 1);
    assert_eq!(results[0]["attempt"], 1);
    assert_eq!(results[0]["request"], "获取数据");
    assert_eq!(results[0]["method"], "GET");
    assert_eq!(results[0]["url"], format!("{}/a", mock.base_url()));
    assert_eq!(results[0]["status"], 200);
    assert_eq!(results[0]["ok"], true);
    assert_eq!(results[0]["error"], serde_json::Value::Null);
    assert!(results[0]["elapsed_ms"].is_u64());
    assert_eq!(results[0]["assertions"].as_array().unwrap().len(), 0);
    assert_eq!(results[1]["request"], "创建数据");
    assert_eq!(results[1]["status"], 200);
    assert_eq!(results[1]["ok"], true);
    assert_eq!(
        results[1]["assertions"][0]["name"],
        "Status code is 200"
    );
    assert_eq!(results[1]["assertions"][0]["passed"], true);
    assert_eq!(results[1]["assertions"][0]["skipped"], false);
    assert_eq!(results[1]["assertions"][0]["error"], serde_json::Value::Null);
    assert_eq!(results[1]["assertions"][1]["name"], "JSON 响应字段");
    assert_eq!(results[1]["assertions"][1]["passed"], true);

    let junit = std::fs::read_to_string(&junit_path).unwrap();
    assert!(junit.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(junit.contains(
        "<testsuites name=\"Apilogue CLI Runner\" tests=\"2\" failures=\"0\""
    ));
    assert!(junit.contains("<testsuite name=\"用户服务 · 本地环境\" tests=\"2\" failures=\"0\""));
    assert!(junit.contains(
        "<testcase classname=\"用户服务.获取数据\" name=\"获取数据 [迭代 1]\""
    ));
    assert!(junit.contains("name=\"创建数据 [迭代 1]\""));
    assert!(!junit.contains("<failure"));

    // 英文运行输出与英文 JUnit 报告（--lang 位于子命令前，也支持子命令后）。
    let en_junit_path = dir.join("report-en.xml");
    let en_output = run_cli(
        &[
            "--lang",
            "en-US",
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-users",
            "--report-junit",
            en_junit_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let en_out = stdout_of(&en_output);
    assert_eq!(
        code_of(&en_output),
        0,
        "stdout:\n{en_out}\nstderr:\n{}",
        stderr_of(&en_output)
    );
    assert!(
        en_out.contains("[iteration 1] GET 获取数据 → 200"),
        "{en_out}"
    );
    assert!(
        en_out.contains("Total 2 · Passed 2 · Failed 0"),
        "{en_out}"
    );
    assert!(en_out.contains("Assertions 2/2"), "{en_out}");
    assert!(!en_out.contains("总计"), "{en_out}");
    let en_junit = std::fs::read_to_string(&en_junit_path).unwrap();
    assert!(en_junit.contains("name=\"获取数据 [iteration 1]\""), "{en_junit}");
    assert!(en_junit.contains("name=\"创建数据 [iteration 1]\""), "{en_junit}");
}

#[test]
fn failing_request_exits_1_and_stop_on_error_stops_remaining() {
    let mock = MockServer::start(|req, _| match req.path() {
        "/fail" => MockResponse::json(500, r#"{"error":"boom"}"#),
        "/ok" => MockResponse::json(200, r#"{"ok":true}"#),
        _ => MockResponse::json(404, "{}"),
    });

    let dir = temp_dir("fail");
    let mut bad = request("req-bad", "失败请求", "GET", "{{base_url}}/fail");
    bad.test_script =
        "pm.test('Status code is 200', function () { pm.response.to.have.status(200); });"
            .into();
    let good = request("req-good", "正常请求", "GET", "{{base_url}}/ok");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-fail", "失败集合", vec![bad, good])],
        ),
    );

    let data_dir = dir.to_str().unwrap();
    let json_path = dir.join("fail.json");
    let junit_path = dir.join("fail.xml");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "失败集合",
            "--report-json",
            json_path.to_str().unwrap(),
            "--report-junit",
            junit_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        1,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    assert!(out.contains("[迭代 1] GET 失败请求 → 500"), "{out}");
    assert!(out.contains("失败"), "{out}");
    assert!(out.contains("总计 2 · 通过 1 · 失败 1"), "{out}");

    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 2);
    assert_eq!(report["summary"]["passed"], 1);
    assert_eq!(report["summary"]["failed"], 1);
    assert_eq!(report["summary"]["assertions_total"], 1);
    assert_eq!(report["summary"]["assertions_passed"], 0);
    assert_eq!(report["results"][0]["ok"], false);
    assert_eq!(report["results"][0]["status"], 500);
    assert_eq!(report["results"][0]["error"], serde_json::Value::Null);
    assert_eq!(report["results"][0]["assertions"][0]["passed"], false);
    assert!(report["results"][0]["assertions"][0]["error"].is_string());
    assert_eq!(report["results"][1]["ok"], true);

    let junit = std::fs::read_to_string(&junit_path).unwrap();
    assert!(junit.contains("tests=\"2\" failures=\"1\""), "{junit}");
    assert!(junit.contains("<failure message=\""), "{junit}");
    assert!(junit.contains("失败请求 [迭代 1]"), "{junit}");
    assert!(junit.contains("Status code is 200"));

    // --stop-on-error：首个请求失败后不再执行后续请求
    let hits_before = mock.hits().len();
    let stop_json = dir.join("fail-stop.json");
    let stop_output = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-fail",
            "--stop-on-error",
            "--report-json",
            stop_json.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(code_of(&stop_output), 1);
    let stop_report = read_json(&stop_json);
    assert_eq!(stop_report["summary"]["total"], 1);
    assert_eq!(stop_report["results"].as_array().unwrap().len(), 1);
    assert_eq!(stop_report["results"][0]["request"], "失败请求");
    assert_eq!(mock.hits().len(), hits_before + 1);
}

#[test]
fn data_file_iterations_override_environment_variables() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));

    let dir = temp_dir("data");
    let environments = vec![environment(
        "env-1",
        "测试环境",
        vec![var("shared", "from-env"), var("only_env", "env-val")],
    )];
    let mut col = collection("col-data", "数据集合", vec![]);
    col.variables = vec![var("shared", "from-collection")];
    let mut first = request(
        "r1",
        "按名称查询",
        "GET",
        "{{base_url}}/items/{{name}}?env={{only_env}}",
    );
    first.headers_text = "X-Shared: {{shared}}\nX-Name: {{name}}".into();
    let mut second = request("r2", "回显名称", "GET", "{{base_url}}/echo?name={{name}}");
    second.headers_text = "X-Shared: {{shared}}".into();
    col.requests = vec![first, second];
    write_state(&dir, &state_with("env-1", environments, vec![col]));

    let csv_path = dir.join("rows.csv");
    std::fs::write(
        &csv_path,
        "name,shared\nalpha,row-alpha\nbeta,row-beta\n",
    )
    .unwrap();
    let data_dir = dir.to_str().unwrap();
    let base_url = mock.base_url();
    let json_path = dir.join("data.json");
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-data",
            "--environment",
            "测试环境",
            "--data",
            csv_path.to_str().unwrap(),
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{}\nstderr:\n{}",
        stdout_of(&output),
        stderr_of(&output)
    );
    let out = stdout_of(&output);
    assert!(out.contains("总计 4 · 通过 4 · 失败 0"), "{out}");
    assert!(out.contains("[迭代 1] GET 按名称查询 → 200"), "{out}");
    assert!(out.contains("[迭代 2] GET 按名称查询 → 200"), "{out}");

    let report = read_json(&json_path);
    assert_eq!(report["iterations"], 2);
    assert_eq!(report["summary"]["total"], 4);
    let iterations: Vec<u64> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["iteration"].as_u64().unwrap())
        .collect();
    assert_eq!(iterations, vec![1, 1, 2, 2]);

    let hits = mock.hits();
    assert_eq!(hits.len(), 4);
    // 迭代 1：alpha（数据文件覆盖环境与集合中的同名变量 shared）
    assert_eq!(hits[0].path(), "/items/alpha");
    assert!(hits[0].target.contains("env=env-val"), "{}", hits[0].target);
    assert_eq!(hits[0].header("x-shared"), Some("row-alpha"));
    assert_eq!(hits[0].header("x-name"), Some("alpha"));
    assert_eq!(hits[1].target, "/echo?name=alpha");
    assert_eq!(hits[1].header("x-shared"), Some("row-alpha"));
    // 迭代 2：beta
    assert_eq!(hits[2].path(), "/items/beta");
    assert_eq!(hits[2].header("x-shared"), Some("row-beta"));
    assert_eq!(hits[2].header("x-name"), Some("beta"));
    assert_eq!(hits[3].target, "/echo?name=beta");
    assert_eq!(hits[3].header("x-shared"), Some("row-beta"));

    // --iterations 超过数据行数时按较小值（2）执行
    let hits_before = mock.hits().len();
    let min_json = dir.join("data-min.json");
    let min_output = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-data",
            "--data",
            csv_path.to_str().unwrap(),
            "--iterations",
            "5",
            "--report-json",
            min_json.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(
        code_of(&min_output),
        0,
        "stdout:\n{}\nstderr:\n{}",
        stdout_of(&min_output),
        stderr_of(&min_output)
    );
    let min_report = read_json(&min_json);
    assert_eq!(min_report["iterations"], 2);
    assert_eq!(min_report["summary"]["total"], 4);
    assert_eq!(mock.hits().len(), hits_before + 4);
}

#[test]
fn json_data_file_and_inline_option_values() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));

    let dir = temp_dir("json-data");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection(
                "col-json",
                "JSON 数据集合",
                vec![request("r1", "按 ID 查询", "GET", "{{base_url}}/j/{{name}}")],
            )],
        ),
    );

    let data_path = dir.join("rows.json");
    std::fs::write(
        &data_path,
        r#"[{"name":"one"},{"name":"two"},{"name":"three"}]"#,
    )
    .unwrap();
    let data_dir = format!("--data-dir={}", dir.display());
    let json_report = dir.join("json-report.json");
    let report_arg = format!("--report-json={}", json_report.display());
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            &data_dir,
            "--collection=col-json",
            "--data",
            data_path.to_str().unwrap(),
            "--iterations=2",
            &report_arg,
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{}\nstderr:\n{}",
        stdout_of(&output),
        stderr_of(&output)
    );
    let report = read_json(&json_report);
    assert_eq!(report["iterations"], 2);
    assert_eq!(report["summary"]["total"], 2);
    let hits = mock.hits();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].path(), "/j/one");
    assert_eq!(hits[1].path(), "/j/two");
}

fn flaky_server() -> MockServer {
    MockServer::start(|_, hit| {
        if hit == 0 {
            MockResponse::json(500, r#"{"error":"flaky"}"#)
        } else {
            MockResponse::json(200, r#"{"ok":true}"#)
        }
    })
}

#[test]
fn retries_retry_failed_request_until_success() {
    let dir = temp_dir("retry");
    let mut req = request("r-flaky", "不稳定接口", "GET", "{{base_url}}/flaky");
    req.test_script =
        "pm.test('Status code is 200', function () { pm.response.to.have.status(200); });"
            .into();
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-retry", "重试集合", vec![req])],
        ),
    );
    let data_dir = dir.to_str().unwrap();

    // 不带 --retries：首次 500 即失败（attempt = 1）
    let mock_no_retry = flaky_server();
    let json_no_retry = dir.join("no-retry.json");
    let base_no_retry = mock_no_retry.base_url();
    let output_no_retry = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "重试集合",
            "--report-json",
            json_no_retry.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_no_retry)],
    );
    assert_eq!(code_of(&output_no_retry), 1);
    let report_no_retry = read_json(&json_no_retry);
    assert_eq!(report_no_retry["results"].as_array().unwrap().len(), 1);
    assert_eq!(report_no_retry["results"][0]["attempt"], 1);
    assert_eq!(report_no_retry["results"][0]["ok"], false);
    assert_eq!(
        report_no_retry["results"][0]["status"], 500,
        "report: {report_no_retry}\nstdout: {}\nstderr: {}",
        stdout_of(&output_no_retry),
        stderr_of(&output_no_retry)
    );
    assert_eq!(mock_no_retry.hits().len(), 1);

    // --retries 1：第 1 次 500，等待 100 ms 后第 2 次 200 → 通过且 attempt = 2
    let mock_retry = flaky_server();
    let json_retry = dir.join("retry.json");
    let base_retry = mock_retry.base_url();
    let output_retry = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-retry",
            "--retries",
            "1",
            "--report-json",
            json_retry.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_retry)],
    );
    let out = stdout_of(&output_retry);
    assert_eq!(
        code_of(&output_retry),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output_retry)
    );
    assert!(out.contains("后重试"), "{out}");
    assert!(out.contains("尝试 2"), "{out}");
    assert!(out.contains("总计 1 · 通过 1 · 失败 0"), "{out}");
    let report_retry = read_json(&json_retry);
    assert_eq!(report_retry["results"].as_array().unwrap().len(), 1);
    assert_eq!(report_retry["results"][0]["attempt"], 2);
    assert_eq!(report_retry["results"][0]["ok"], true);
    assert_eq!(report_retry["results"][0]["status"], 200);
    assert_eq!(report_retry["summary"]["passed"], 1);
    assert_eq!(report_retry["summary"]["failed"], 0);
    assert_eq!(report_retry["results"][0]["assertions"][0]["passed"], true);
    assert_eq!(mock_retry.hits().len(), 2);
}

#[test]
fn script_inheritance_runs_collection_folders_then_request() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));

    let dir = temp_dir("inherit");
    let mut col = collection("col-script", "脚本集合", vec![]);
    col.pre_request_script = "pm.environment.set('order', 'col');".into();
    col.test_script = "pm.test('集合测试', function () { pm.expect(1).to.equal(1); });".into();
    col.folders = vec![
        FolderData {
            id: "f1".into(),
            name: "外层".into(),
            pre_request_script:
                "pm.environment.set('order', pm.environment.get('order') + '>f1');".into(),
            test_script: "pm.test('外层文件夹测试', function () { pm.expect(1).to.equal(1); });"
                .into(),
            ..Default::default()
        },
        FolderData {
            id: "f2".into(),
            name: "内层".into(),
            parent_id: Some("f1".into()),
            pre_request_script:
                "pm.environment.set('order', pm.environment.get('order') + '>f2');".into(),
            test_script: "pm.test('内层文件夹测试', function () { pm.expect(1).to.equal(1); });"
                .into(),
            ..Default::default()
        },
    ];
    let mut req = request("r1", "继承脚本", "GET", "{{base_url}}/inherit");
    req.folder_id = Some("f2".into());
    req.pre_request_script =
        "pm.environment.set('order', pm.environment.get('order') + '>req');".into();
    req.test_script = "pm.test('请求测试', function () { pm.expect(1).to.equal(1); });\npm.test.skip('跳过项');".into();
    req.headers_text = "X-Order: {{order}}".into();
    col.requests = vec![req];
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![col],
        ),
    );

    let json_path = dir.join("inherit.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-script",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{}\nstderr:\n{}",
        stdout_of(&output),
        stderr_of(&output)
    );
    let hits = mock.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].header("x-order"), Some("col>f1>f2>req"));

    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 1);
    assert_eq!(report["summary"]["passed"], 1);
    assert_eq!(report["summary"]["failed"], 0);
    assert_eq!(report["summary"]["assertions_total"], 5);
    // 跳过的断言 passed=true 但不算入 assertions_passed
    assert_eq!(report["summary"]["assertions_passed"], 4);
    let assertions = report["results"][0]["assertions"].as_array().unwrap();
    let names: Vec<&str> = assertions
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "集合测试",
            "外层文件夹测试",
            "内层文件夹测试",
            "请求测试",
            "跳过项"
        ]
    );
    assert_eq!(assertions[4]["skipped"], true);
}

#[test]
fn flow_control_set_next_request_skip_and_stop() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));
    let dir = temp_dir("flow");
    let mut start = request("r1", "开始", "GET", "{{base_url}}/start");
    start.pre_request_script = "pm.execution.setNextRequest('r2');".into();
    let mut skipped = request("r2", "跳过", "GET", "{{base_url}}/skip");
    skipped.pre_request_script =
        "pm.execution.skipRequest(); pm.execution.setNextRequest('目标');".into();
    let mut target = request("r3", "目标", "GET", "{{base_url}}/target");
    target.test_script = "pm.test('目标成功', () => pm.expect(pm.response.code).to.equal(200));\npm.execution.setNextRequest(null);".into();
    let after = request("r4", "不应执行", "GET", "{{base_url}}/after");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection(
                "col-flow",
                "流程集合",
                vec![start, skipped, target, after],
            )],
        ),
    );
    let json_path = dir.join("flow.json");
    let junit_path = dir.join("flow.xml");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-flow",
            "--report-json",
            json_path.to_str().unwrap(),
            "--report-junit",
            junit_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    assert!(out.contains("已跳过"), "{out}");
    assert!(out.contains("停止运行"), "{out}");
    let paths: Vec<String> = mock
        .hits()
        .iter()
        .map(|hit| hit.path().to_string())
        .collect();
    assert_eq!(paths, vec!["/start", "/target"]);
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 3);
    assert_eq!(report["summary"]["passed"], 3);
    assert_eq!(report["summary"]["failed"], 0);
    assert_eq!(report["results"][0]["request"], "开始");
    assert_eq!(report["results"][1]["request"], "跳过");
    assert_eq!(report["results"][1]["ok"], true);
    assert_eq!(report["results"][1]["skipped"], true);
    assert_eq!(report["results"][2]["request"], "目标");
    assert_eq!(report["results"][2]["status"], 200);
    assert_eq!(
        report["results"][2]["assertions"][0]["passed"],
        true
    );
    let junit = std::fs::read_to_string(&junit_path).unwrap();
    assert!(junit.contains("<skipped/>"), "{junit}");
}

#[test]
fn flow_control_unknown_target_stops_run() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));
    let dir = temp_dir("flow-unknown");
    let mut first = request("r1", "第一", "GET", "{{base_url}}/first");
    first.pre_request_script = "pm.execution.setNextRequest('不存在');".into();
    let second = request("r2", "不应执行", "GET", "{{base_url}}/second");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-unknown", "未知目标", vec![first, second])],
        ),
    );
    let json_path = dir.join("unknown.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-unknown",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(code_of(&output), 0, "stdout:\n{}\nstderr:\n{}", stdout_of(&output), stderr_of(&output));
    let out = stdout_of(&output);
    assert!(out.contains("未找到请求"), "{out}");
    let paths: Vec<String> = mock
        .hits()
        .iter()
        .map(|hit| hit.path().to_string())
        .collect();
    assert_eq!(paths, vec!["/first"]);
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 1);
}

#[test]
fn cookie_jar_persists_across_requests_and_respects_manual_cookie() {
    let mock = MockServer::start(|req, _| match req.path() {
        "/set" => MockResponse::json(200, r#"{"ok":true}"#)
            .header("Set-Cookie", "sid=abc; Path=/; HttpOnly"),
        "/echo" => MockResponse::json(
            200,
            &format!(
                "{{\"cookie\":\"{}\"}}",
                req.header("cookie").unwrap_or("")
            ),
        ),
        _ => MockResponse::json(404, r#"{"error":"not found"}"#),
    });
    let dir = temp_dir("cookie-jar");
    let set = request("r1", "设置 Cookie", "GET", "{{base_url}}/set");
    let mut echo = request("r2", "携带 Cookie", "GET", "{{base_url}}/echo");
    echo.headers_text = "Cookie: manual=1; sid=manual-sid".into();
    echo.test_script = "pm.test('手动同名 Cookie 优先', () => pm.expect(pm.response.json().cookie).to.include('sid=manual-sid'));\npm.test('保留手动 Cookie', () => pm.expect(pm.response.json().cookie).to.include('manual=1'));\npm.test('未被 Jar 同名覆盖', () => pm.expect(pm.response.json().cookie).to.not.include('sid=abc'));".into();
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-cookie", "Cookie 集合", vec![set, echo])],
        ),
    );
    let json_path = dir.join("cookie.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-cookie",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    let hits = mock.hits();
    assert_eq!(hits.len(), 2);
    let cookie = hits[1].header("cookie").unwrap_or("");
    assert!(cookie.contains("manual=1"), "cookie={cookie}");
    assert!(cookie.contains("sid=manual-sid"), "cookie={cookie}");
    assert!(!cookie.contains("sid=abc"), "cookie={cookie}");
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["passed"], 2);
    assert_eq!(report["results"][1]["assertions"][0]["passed"], true);
    assert_eq!(report["results"][1]["assertions"][1]["passed"], true);
    assert_eq!(report["results"][1]["assertions"][2]["passed"], true);
}

#[test]
fn script_timeout_option_limits_script_execution() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));
    let dir = temp_dir("script-timeout");
    let mut looping = request("r1", "超时脚本", "GET", "{{base_url}}/never");
    looping.pre_request_script = "while (true) {}".into();
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-timeout", "超时集合", vec![looping])],
        ),
    );
    let json_path = dir.join("timeout.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-timeout",
            "--script-timeout-ms",
            "100",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(code_of(&output), 1);
    assert!(mock.hits().is_empty());
    let report = read_json(&json_path);
    assert_eq!(report["results"][0]["ok"], false);
    let error = report["results"][0]["error"].as_str().unwrap_or("");
    assert!(error.contains("超时"), "error={error}");
}

#[test]
fn pre_request_script_error_fails_request_without_sending() {
    let mock = MockServer::start(|_, _| MockResponse::json(200, r#"{"ok":true}"#));

    let dir = temp_dir("pre-error");
    let mut broken = request("r1", "预脚本失败", "GET", "{{base_url}}/never");
    broken.pre_request_script = "throw new Error('预脚本失败');".into();
    let ok = request("r2", "后续请求", "GET", "{{base_url}}/after");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-pre", "预脚本集合", vec![broken, ok])],
        ),
    );

    let json_path = dir.join("pre-error.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-pre",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    assert_eq!(code_of(&output), 1);
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 2);
    assert_eq!(report["summary"]["failed"], 1);
    assert_eq!(report["results"][0]["status"], serde_json::Value::Null);
    assert_eq!(report["results"][0]["ok"], false);
    let error = report["results"][0]["error"].as_str().unwrap();
    assert!(error.starts_with("Pre-request 脚本执行失败："), "{error}");
    assert_eq!(report["results"][0]["assertions"].as_array().unwrap().len(), 0);
    assert_eq!(report["results"][1]["ok"], true);
    let hits = mock.hits();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path(), "/after");
}

#[test]
fn http_error_is_reported_without_running_tests() {
    // 取一个已释放的本地端口以触发连接失败
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let dir = temp_dir("http-error");
    let mut req = request("r1", "连接失败", "GET", &format!("http://{addr}/closed"));
    req.test_script = "pm.test('不应执行', function () { pm.expect(true).to.equal(true); });".into();
    req.auth.kind = "inherit".into();
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![collection("col-http", "网络错误集合", vec![req])],
        ),
    );

    let json_path = dir.join("http-error.json");
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-http",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        1,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    assert!(out.contains("无响应"), "{out}");
    assert!(out.contains("失败"), "{out}");
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["failed"], 1);
    assert_eq!(report["results"][0]["status"], serde_json::Value::Null);
    assert_eq!(report["results"][0]["ok"], false);
    assert!(report["results"][0]["error"].is_string());
    assert_eq!(
        report["results"][0]["assertions"].as_array().unwrap().len(),
        0
    );
}

#[test]
fn error_paths_exit_with_code_2_and_chinese_messages() {
    let dir = temp_dir("errors");
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![
                collection(
                    "col-a",
                    "集合甲",
                    vec![request("r1", "请求一", "GET", "http://127.0.0.1:1/x")],
                ),
                CollectionData {
                    id: "col-empty".into(),
                    name: "空集合".into(),
                    ..Default::default()
                },
            ],
        ),
    );
    let data_dir = dir.to_str().unwrap();

    let has_chinese = |text: &str| text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));

    // 未知选项
    let unknown = run_cli(&["run", "--data-dir", data_dir, "--bogus"], &[]);
    assert_eq!(code_of(&unknown), 2);
    let err = stderr_of(&unknown);
    assert!(err.contains("未知选项"), "{err}");
    assert!(has_chinese(&err), "{err}");

    // 缺少 --collection
    let missing = run_cli(&["run", "--data-dir", data_dir], &[]);
    assert_eq!(code_of(&missing), 2);
    assert!(stderr_of(&missing).contains("--collection"), "{}", stderr_of(&missing));

    // 非法数字
    let bad_number = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-a",
            "--iterations",
            "abc",
        ],
        &[],
    );
    assert_eq!(code_of(&bad_number), 2);
    assert!(
        stderr_of(&bad_number).contains("不是有效整数"),
        "{}",
        stderr_of(&bad_number)
    );

    // 缺少参数值
    let no_value = run_cli(&["run", "--data-dir", data_dir, "--collection"], &[]);
    assert_eq!(code_of(&no_value), 2);
    assert!(
        stderr_of(&no_value).contains("缺少参数值"),
        "{}",
        stderr_of(&no_value)
    );

    // 未知命令
    let unknown_command = run_cli(&["bogus"], &[]);
    assert_eq!(code_of(&unknown_command), 2);
    assert!(stderr_of(&unknown_command).contains("未知命令"));

    // 状态文件不存在 / 损坏
    let empty_dir = temp_dir("no-state");
    let no_state = run_cli(
        &[
            "run",
            "--data-dir",
            empty_dir.to_str().unwrap(),
            "--collection",
            "col-a",
        ],
        &[],
    );
    assert_eq!(code_of(&no_state), 2);
    assert!(stderr_of(&no_state).contains("无法读取状态文件"));

    let no_state_list = run_cli(&["list", "--data-dir", empty_dir.to_str().unwrap()], &[]);
    assert_eq!(code_of(&no_state_list), 2);
    assert!(stderr_of(&no_state_list).contains("无法读取状态文件"));

    let broken_dir = temp_dir("broken-state");
    std::fs::write(broken_dir.join("state.json"), "{ 不是合法 JSON").unwrap();
    let broken_state = run_cli(
        &["list", "--data-dir", broken_dir.to_str().unwrap()],
        &[],
    );
    assert_eq!(code_of(&broken_state), 2);
    assert!(stderr_of(&broken_state).contains("无法读取状态文件"));

    // 集合不存在：错误中列出可用集合
    let no_collection = run_cli(
        &["run", "--data-dir", data_dir, "--collection", "不存在的集合"],
        &[],
    );
    assert_eq!(code_of(&no_collection), 2);
    let err = stderr_of(&no_collection);
    assert!(err.contains("找不到集合"), "{err}");
    assert!(err.contains("集合甲"), "{err}");
    assert!(err.contains("col-a"), "{err}");

    // 环境不存在：错误中列出可用环境
    let no_environment = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-a",
            "--environment",
            "不存在的环境",
        ],
        &[],
    );
    assert_eq!(code_of(&no_environment), 2);
    let err = stderr_of(&no_environment);
    assert!(err.contains("找不到环境"), "{err}");
    assert!(err.contains("测试环境"), "{err}");

    // 数据文件不存在 / 损坏 / 空
    let missing_data = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-a",
            "--data",
            dir.join("nope.csv").to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(code_of(&missing_data), 2);
    assert!(stderr_of(&missing_data).contains("无法读取数据文件"));

    let bad_data = dir.join("bad.json");
    std::fs::write(&bad_data, "[{\"name\": ").unwrap();
    let corrupt_data = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-a",
            "--data",
            bad_data.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(code_of(&corrupt_data), 2);
    assert!(
        stderr_of(&corrupt_data).contains("数据文件解析失败"),
        "{}",
        stderr_of(&corrupt_data)
    );

    let empty_data = dir.join("empty.csv");
    std::fs::write(&empty_data, "name\n").unwrap();
    let no_rows = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "col-a",
            "--data",
            empty_data.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(code_of(&no_rows), 2);
    assert!(
        stderr_of(&no_rows).contains("数据文件解析失败"),
        "{}",
        stderr_of(&no_rows)
    );
    assert!(
        stderr_of(&no_rows).contains("没有数据行"),
        "{}",
        stderr_of(&no_rows)
    );

    // 报告写入失败（目录不存在）→ 2；空集合不发送请求
    let bad_report = dir.join("no-such-dir").join("report.json");
    let report_failure = run_cli(
        &[
            "run",
            "--data-dir",
            data_dir,
            "--collection",
            "空集合",
            "--report-json",
            bad_report.to_str().unwrap(),
        ],
        &[],
    );
    assert_eq!(
        code_of(&report_failure),
        2,
        "stdout:\n{}\nstderr:\n{}",
        stdout_of(&report_failure),
        stderr_of(&report_failure)
    );
    assert!(
        stderr_of(&report_failure).contains("无法写入报告文件"),
        "{}",
        stderr_of(&report_failure)
    );
}

#[test]
fn global_network_proxy_bypass_and_request_override_apply() {
    let proxy = MockServer::start(|_, _| MockResponse::json(200, r#"{"via":"proxy"}"#));
    let direct = MockServer::start(|_, _| MockResponse::json(200, r#"{"via":"direct"}"#));
    let override_proxy =
        MockServer::start(|_, _| MockResponse::json(200, r#"{"via":"override"}"#));
    let dir = temp_dir("network-proxy");
    let mut proxied = request("r1", "全局代理", "GET", "http://example.invalid/via-proxy");
    proxied.test_script =
        "pm.test('走全局代理', () => pm.expect(pm.response.json().via).to.equal('proxy'));"
            .into();
    let mut bypassed = request("r2", "绕过代理", "GET", "{{base_url}}/direct");
    bypassed.test_script =
        "pm.test('命中 NO_PROXY 直连', () => pm.expect(pm.response.json().via).to.equal('direct'));"
            .into();
    let mut overridden = request("r3", "请求级代理", "GET", "http://example.invalid/override");
    overridden.proxy = override_proxy.base_url();
    overridden.test_script =
        "pm.test('请求代理优先', () => pm.expect(pm.response.json().via).to.equal('override'));"
            .into();
    let mut state = state_with(
        "env-1",
        vec![environment("env-1", "测试环境", vec![])],
        vec![collection(
            "col-network",
            "网络集合",
            vec![proxied, bypassed, overridden],
        )],
    );
    state.network.proxy_mode = "custom".into();
    state.network.proxy_host = "127.0.0.1".into();
    state.network.proxy_port = proxy.addr.port().to_string();
    state.network.proxy_bypass = "127.0.0.1".into();
    write_state(&dir, &state);
    let json_path = dir.join("network.json");
    let base_url = direct.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-network",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    let report = read_json(&json_path);
    assert_eq!(report["summary"]["total"], 3);
    assert_eq!(report["summary"]["failed"], 0);
    let proxy_hits = proxy.hits();
    assert_eq!(proxy_hits.len(), 1);
    assert!(
        proxy_hits[0].target.contains("http://example.invalid/via-proxy"),
        "target={}",
        proxy_hits[0].target
    );
    let direct_hits = direct.hits();
    assert_eq!(direct_hits.len(), 1);
    assert_eq!(direct_hits[0].path(), "/direct");
    let override_hits = override_proxy.hits();
    assert_eq!(override_hits.len(), 1);
    assert!(
        override_hits[0].target.contains("http://example.invalid/override"),
        "target={}",
        override_hits[0].target
    );
}

#[test]
fn oauth2_expired_token_is_refreshed_and_reused_within_run() {
    let mock = MockServer::start(|req, _| match req.path() {
        "/token" => MockResponse::json(
            200,
            r#"{"access_token":"fresh-token","refresh_token":"new-refresh","expires_in":3600,"token_type":"Bearer"}"#,
        ),
        "/api1" | "/api2" => MockResponse::json(
            200,
            &format!(
                "{{\"authorization\":\"{}\"}}",
                req.header("authorization").unwrap_or("")
            ),
        ),
        _ => MockResponse::json(404, r#"{"error":"not found"}"#),
    });
    let dir = temp_dir("oauth-refresh");
    let mut first = request("r1", "首次调用", "GET", "{{base_url}}/api1");
    first.auth.kind = "inherit".into();
    first.test_script = "pm.test('自动刷新令牌', () => pm.expect(pm.response.json().authorization).to.equal('Bearer fresh-token'));".into();
    let mut second = request("r2", "复用刷新令牌", "GET", "{{base_url}}/api2");
    second.auth.kind = "inherit".into();
    second.test_script = "pm.test('复用缓存令牌', () => pm.expect(pm.response.json().authorization).to.equal('Bearer fresh-token'));".into();
    let mut col = collection("col-oauth", "OAuth 集合", vec![first, second]);
    col.auth = AuthData {
        kind: "oauth2".into(),
        oauth_token_url: "{{base_url}}/token".into(),
        oauth_client_id: "cli-client".into(),
        oauth_client_secret: "cli-secret".into(),
        oauth_refresh_token: "old-refresh".into(),
        oauth_access_token: "expired-token".into(),
        oauth_expires_at_ms: 1,
        ..Default::default()
    };
    write_state(
        &dir,
        &state_with(
            "env-1",
            vec![environment("env-1", "测试环境", vec![])],
            vec![col],
        ),
    );
    let json_path = dir.join("oauth.json");
    let base_url = mock.base_url();
    let output = run_cli(
        &[
            "run",
            "--data-dir",
            dir.to_str().unwrap(),
            "--collection",
            "col-oauth",
            "--report-json",
            json_path.to_str().unwrap(),
        ],
        &[("APILOGUE_BASE_URL", &base_url)],
    );
    let out = stdout_of(&output);
    assert_eq!(
        code_of(&output),
        0,
        "stdout:\n{out}\nstderr:\n{}",
        stderr_of(&output)
    );
    assert!(out.contains("通过 2"), "{out}");
    let hits = mock.hits();
    let token_hits: Vec<&RecordedRequest> = hits.iter().filter(|h| h.path() == "/token").collect();
    assert_eq!(token_hits.len(), 1, "token requests: {token_hits:?}");
    let token_body = &token_hits[0].body;
    assert!(token_body.contains("grant_type=refresh_token"), "{token_body}");
    assert!(token_body.contains("refresh_token=old-refresh"), "{token_body}");
    assert!(token_body.contains("client_id=cli-client"), "{token_body}");
    assert!(token_body.contains("client_secret=cli-secret"), "{token_body}");
    assert_eq!(
        hits.iter().filter(|h| h.path() == "/api1" || h.path() == "/api2").count(),
        2
    );
}
