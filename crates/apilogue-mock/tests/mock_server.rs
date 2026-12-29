//! `apilogue-mock` 集成测试：全部通过原始 `TcpStream` 发送 HTTP 请求。

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use apilogue_mock::{MockRoute, MockServer, MockServerConfig, MockTlsConfig};

fn route(id: &str, name: &str, method: &str, path: &str, status: u16, body: &str) -> MockRoute {
    MockRoute {
        id: id.to_string(),
        name: name.to_string(),
        method: method.to_string(),
        path: path.to_string(),
        status,
        headers: Vec::new(),
        body: body.to_string(),
        delay_ms: 0,
        variables: BTreeMap::new(),
    }
}

fn base_config(routes: Vec<MockRoute>) -> MockServerConfig {
    MockServerConfig {
        port: 0,
        auto_port: false,
        cors_enabled: false,
        routes,
        tls: None,
    }
}

struct RawResponse {
    status: u16,
    headers: BTreeMap<String, String>,
    body: String,
}

/// 发送原始 HTTP 请求并读取到连接关闭。
fn send_raw(port: u16, method: &str, target: &str, extra_headers: &str, body: &str) -> RawResponse {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("连接 Mock Server 失败");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut request = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
    if !body.is_empty() && !extra_headers.to_ascii_lowercase().contains("content-length") {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str(extra_headers);
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).unwrap();
    stream.flush().unwrap();

    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let raw = String::from_utf8_lossy(&bytes).into_owned();
    let (head, body_part) = match raw.find("\r\n\r\n") {
        Some(pos) => (&raw[..pos], &raw[pos + 4..]),
        None => (&raw[..], ""),
    };
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let mut headers = BTreeMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    RawResponse {
        status,
        headers,
        body: body_part.to_string(),
    }
}

fn sample_routes() -> Vec<MockRoute> {
    let mut users_create = route(
        "r-users",
        "创建用户",
        "POST",
        "/v1/users",
        201,
        "{\"created\":true,\"name\":\"{{user_name}}\"}",
    );
    users_create.headers = vec![
        ("X-Tenant".to_string(), "{{tenant}}".to_string()),
        ("Content-Type".to_string(), "application/json; charset=utf-8".to_string()),
    ];
    users_create
        .variables
        .insert("user_name".to_string(), "默认用户".to_string());
    users_create
        .variables
        .insert("tenant".to_string(), "acme".to_string());

    // status = 0（<100）用于验证按 200 处理。
    let mut users_detail = route(
        "r-user-detail",
        "用户详情",
        "GET",
        "/v1/users/:id",
        0,
        "",
    );
    users_detail.body =
        "{\"id\":\"{{id}}\",\"x\":\"{{x}}\",\"base\":\"{{base}}\",\"trace\":\"{{$guid}}\"}".to_string();
    users_detail.headers = vec![
        ("X-User-Id".to_string(), "{{id}}".to_string()),
        ("X-Trace".to_string(), "{{$guid}}".to_string()),
    ];
    users_detail
        .variables
        .insert("id".to_string(), "fallback-id".to_string());
    users_detail
        .variables
        .insert("x".to_string(), "fallback-x".to_string());
    users_detail
        .variables
        .insert("base".to_string(), "base-value".to_string());

    let wildcard = route(
        "r-wild",
        "通配",
        "*",
        "/static/*",
        200,
        "wildcard:{{$randomInt}}",
    );

    let ok = route("r-ok", "健康检查", "GET", "/health", 200, "ok");

    vec![users_detail, users_create, wildcard, ok]
}

#[test]
fn routes_match_render_templates_and_handle_cors_preflight() {
    let mut config = base_config(sample_routes());
    config.cors_enabled = true;
    let server = MockServer::start(config).expect("启动 Mock Server 失败");
    let port = server.local_addr().port();
    assert_eq!(server.local_addr().ip().to_string(), "127.0.0.1");
    assert_eq!(server.base_url(), format!("http://127.0.0.1:{port}"));

    // 1. GET 带 :id、query 覆盖基础变量，{{$guid}} 渲染为非模板内容。
    let response = send_raw(port, "GET", "/v1/users/42?x=9", "", "");
    assert_eq!(response.status, 200, "status<100 应按 200 处理");
    assert!(response.headers.get("content-type").unwrap().starts_with("application/json"));
    assert_eq!(response.headers.get("x-user-id").unwrap(), "42");
    assert_eq!(response.headers.get("connection").unwrap(), "close");
    assert_eq!(
        response.headers.get("access-control-allow-origin").unwrap(),
        "*"
    );
    let trace = response.headers.get("x-trace").unwrap();
    assert!(!trace.contains("{{"), "动态变量应已渲染：{trace}");
    assert!(!trace.is_empty());
    let body = &response.body;
    assert!(body.contains("\"id\":\"42\""), "body={body}");
    assert!(body.contains("\"x\":\"9\""), "query 应覆盖基础变量：{body}");
    assert!(body.contains("\"base\":\"base-value\""), "body={body}");
    assert!(!body.contains("{{"), "body 不应残留模板：{body}");
    assert!(
        response
            .headers
            .get("content-length")
            .is_some_and(|v| v == &body.len().to_string())
    );

    // 2. POST 命中并应用自身 Content-Type / 变量。
    let post = send_raw(
        port,
        "POST",
        "/v1/users",
        "Content-Type: application/json\r\n",
        "{\"name\":\"林\"}",
    );
    assert_eq!(post.status, 201);
    assert_eq!(post.headers.get("x-tenant").unwrap(), "acme");
    assert_eq!(
        post.headers.get("content-type").unwrap(),
        "application/json; charset=utf-8"
    );
    assert_eq!(post.body, "{\"created\":true,\"name\":\"默认用户\"}");

    // 3. 默认 Content-Type 应为 application/json; charset=utf-8（即使路由没写）。
    let health = send_raw(port, "GET", "/health", "", "");
    assert_eq!(health.status, 200);
    assert_eq!(
        health.headers.get("content-type").unwrap(),
        "application/json; charset=utf-8"
    );
    assert_eq!(health.body, "ok");

    // 4. 通配路由与末尾斜杠宽松。
    let wildcard = send_raw(port, "DELETE", "/static/a/b/c/", "", "");
    assert_eq!(wildcard.status, 200);
    assert!(wildcard.body.starts_with("wildcard:"), "body={}", wildcard.body);
    assert!(!wildcard.body.contains("{{"), "body={}", wildcard.body);
    let wildcard_root = send_raw(port, "PATCH", "/static", "", "");
    assert_eq!(wildcard_root.status, 200, "* 应匹配空剩余路径");

    // 5. HEAD：不输出 body 但保留 Content-Length。
    let head = send_raw(port, "HEAD", "/health", "", "");
    assert_eq!(head.status, 200);
    assert_eq!(head.headers.get("content-length").unwrap(), "2");
    assert!(head.body.is_empty(), "HEAD 不应输出响应体");

    // 6. 未知路径 404 JSON。
    let missing = send_raw(port, "GET", "/x?y=1", "", "");
    assert_eq!(missing.status, 404);
    assert!(missing.headers.get("content-type").unwrap().starts_with("application/json"));
    assert_eq!(
        missing.body,
        "{\"error\":\"no mock route\",\"method\":\"GET\",\"path\":\"/x\"}"
    );

    // 7. OPTIONS 预检 204 + CORS 头。
    let preflight = send_raw(
        port,
        "OPTIONS",
        "/v1/users/42",
        "Origin: http://example.com\r\nAccess-Control-Request-Method: GET\r\n",
        "",
    );
    assert_eq!(preflight.status, 204);
    assert_eq!(
        preflight.headers.get("access-control-allow-origin").unwrap(),
        "*"
    );
    assert_eq!(
        preflight
            .headers
            .get("access-control-allow-methods")
            .unwrap(),
        "GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS"
    );
    assert_eq!(
        preflight.headers.get("access-control-allow-headers").unwrap(),
        "*"
    );
    assert_eq!(preflight.headers.get("access-control-max-age").unwrap(), "600");
    assert!(preflight.body.is_empty());
    assert_eq!(preflight.headers.get("connection").unwrap(), "close");

    // 日志：最新在前，含预检 / 404 / 命中。
    let logs = server.logs();
    assert_eq!(logs.len(), 8);
    assert!(!logs[0].matched);
    assert_eq!(logs[0].note, "OPTIONS 预检");
    assert_eq!(logs[0].route_name, "");
    assert_eq!(logs[0].status, 204);
    assert_eq!(logs[0].method, "OPTIONS");
    assert_eq!(logs[1].status, 404);
    assert_eq!(logs[1].note, "未匹配路由");
    assert!(!logs[1].matched);
    // id 递增（最新在前即 id 从大到小）。
    assert!(logs[0].id > logs[1].id);
    let detail = logs
        .iter()
        .find(|l| l.route_name == "用户详情")
        .expect("应记录命中路由日志");
    assert!(detail.matched);
    assert_eq!(detail.note, "命中路由");
    assert_eq!(detail.status, 200);
    assert_eq!(detail.method, "GET");
    assert!(detail.path.starts_with("/v1/users/42"));
    assert!(detail.timestamp_ms > 0);

    server.shutdown();
    server.shutdown(); // 幂等
    assert!(
        TcpStream::connect_timeout(&server.local_addr(), Duration::from_millis(500)).is_err(),
        "shutdown 后端口不应再接受连接"
    );
}

#[test]
fn explicit_options_route_takes_priority_over_preflight() {
    let mut config = base_config(vec![route("r-opt", "显式预检", "OPTIONS", "/custom", 202, "custom")]);
    config.cors_enabled = true;
    let server = MockServer::start(config).unwrap();
    let port = server.local_addr().port();
    let response = send_raw(port, "OPTIONS", "/custom", "", "");
    assert_eq!(response.status, 202);
    assert_eq!(response.body, "custom");
    assert!(response.headers.contains_key("access-control-allow-origin"));
    let log = &server.logs()[0];
    assert!(log.matched);
    assert_eq!(log.route_name, "显式预检");
    assert_eq!(log.note, "命中路由");
}

#[test]
fn delay_logs_clear_and_shutdown() {
    let mut slow = route("r-slow", "慢接口", "GET", "/slow", 200, "slow-ok");
    slow.delay_ms = 30;
    let server = MockServer::start(base_config(vec![slow])).unwrap();
    let port = server.local_addr().port();

    let started = Instant::now();
    let response = send_raw(port, "GET", "/slow", "", "");
    let wall = started.elapsed().as_millis() as u64;
    assert_eq!(response.status, 200);
    assert_eq!(response.body, "slow-ok");
    assert!(wall >= 25, "延迟过短：{wall}ms");

    let logs = server.logs();
    assert_eq!(logs.len(), 1);
    let entry = &logs[0];
    assert!(entry.matched);
    assert_eq!(entry.route_name, "慢接口");
    assert_eq!(entry.status, 200);
    assert_eq!(entry.method, "GET");
    assert_eq!(entry.note, "命中路由");
    assert!(entry.elapsed_ms >= 25, "elapsed_ms 应包含延迟：{}", entry.elapsed_ms);
    assert!(entry.timestamp_ms > 0);

    // 再来一次未匹配，验证最新在前。
    let missing = send_raw(port, "GET", "/nope", "", "");
    assert_eq!(missing.status, 404);
    let logs = server.logs();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].status, 404);
    assert!(!logs[0].matched);
    assert_eq!(logs[1].route_name, "慢接口");
    assert!(logs[0].id > logs[1].id);

    server.clear_logs();
    assert!(server.logs().is_empty());
    // 清空后 id 继续递增。
    let _ = send_raw(port, "GET", "/slow", "", "");
    let after = server.logs();
    assert_eq!(after.len(), 1);
    assert!(after[0].id > logs[0].id);

    let addr = server.local_addr();
    server.shutdown();
    assert!(
        TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_err(),
        "shutdown 后连接应失败"
    );
}

#[test]
fn logs_are_capped_at_200() {
    let server = MockServer::start(base_config(vec![route("r", "健康", "GET", "/h", 200, "ok")])).unwrap();
    let port = server.local_addr().port();
    for _ in 0..205 {
        let response = send_raw(port, "GET", "/h", "", "");
        assert_eq!(response.status, 200);
    }
    let logs = server.logs();
    assert_eq!(logs.len(), 200);
    assert!(logs[0].id > logs[199].id);
}

#[test]
fn occupied_port_auto_bumps_or_errors() {
    // 占用一个端口并保持监听。
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let occupied_port = occupied.local_addr().unwrap().port();

    // auto_port=true：自动换端口并仍能响应。
    let mut config = base_config(vec![route("r", "健康", "GET", "/health", 200, "ok")]);
    config.port = occupied_port;
    config.auto_port = true;
    let server = MockServer::start(config).expect("auto_port 应自动换端口");
    assert_ne!(server.local_addr().port(), occupied_port);
    assert!(server.local_addr().port() > occupied_port);
    assert!(server.local_addr().port() <= occupied_port.saturating_add(20));
    let response = send_raw(server.local_addr().port(), "GET", "/health", "", "");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, "ok");
    server.shutdown();

    // auto_port=false：返回中文 Err。
    let mut config = base_config(vec![route("r", "健康", "GET", "/health", 200, "ok")]);
    config.port = occupied_port;
    config.auto_port = false;
    let error = match MockServer::start(config) {
        Ok(_) => panic!("占用端口且 auto_port=false 应失败"),
        Err(err) => err,
    };
    assert!(error.contains("127.0.0.1"), "err={error}");
    assert!(error.contains(&occupied_port.to_string()), "err={error}");
    assert!(
        error.contains("端口已被占用") || error.contains("已被占用"),
        "err={error}"
    );

    // port=0 正常分配。
    let server = MockServer::start(base_config(vec![route("r", "健康", "GET", "/health", 200, "ok")])).unwrap();
    assert_ne!(server.local_addr().port(), 0);
    assert_ne!(server.local_addr().port(), occupied_port);
    drop(occupied);
}

#[test]
fn tls_configuration_errors_are_chinese() {
    // 缺失文件。
    let mut config = base_config(vec![]);
    config.tls = Some(MockTlsConfig {
        p12_path: "C:/definitely/not/exist/mock-server.p12".to_string(),
        password: "secret".to_string(),
    });
    let error = match MockServer::start(config) {
        Ok(_) => panic!("缺失证书文件应失败"),
        Err(err) => err,
    };
    assert!(error.contains("Mock HTTPS") && error.contains("读取"), "err={error}");

    // 空路径。
    let mut config = base_config(vec![]);
    config.tls = Some(MockTlsConfig {
        p12_path: "   ".to_string(),
        password: String::new(),
    });
    let error = match MockServer::start(config) {
        Ok(_) => panic!("空证书路径应失败"),
        Err(err) => err,
    };
    assert!(error.contains("Mock HTTPS"), "err={error}");

    // 无效 p12 内容。
    let path = std::env::temp_dir().join(format!(
        "apilogue-mock-invalid-{}.p12",
        std::process::id()
    ));
    std::fs::write(&path, b"not a pkcs12 file").unwrap();
    let mut config = base_config(vec![]);
    config.tls = Some(MockTlsConfig {
        p12_path: path.to_string_lossy().into_owned(),
        password: "wrong".to_string(),
    });
    let error = match MockServer::start(config) {
        Ok(_) => panic!("无效 p12 应失败"),
        Err(err) => err,
    };
    let _ = std::fs::remove_file(&path);
    assert!(error.contains("Mock HTTPS"), "err={error}");
    assert!(error.contains(".p12"), "err={error}");
}

#[test]
fn minimal_http_parser_handles_lf_headers_and_body() {
    // 路由与方法匹配、请求体被丢弃不阻塞、兼容 \n 换行。
    let server = MockServer::start(base_config(vec![
        route("r-post", "提交", "post", "/submit", 200, "done"),
        route("r-root", "根", "GET", "", 200, "root"),
    ]))
    .unwrap();
    let port = server.local_addr().port();

    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let body = "a=1&b=2";
    let request = format!(
        "POST /submit?q=a%20b HTTP/1.1\nHost: localhost\nContent-Length: {}\n\n{}",
        body.len(),
        body
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    assert!(raw.starts_with("HTTP/1.1 200 OK\r\n"), "raw={raw}");
    assert!(raw.ends_with("\r\n\r\ndone"), "raw={raw}");

    // 空串路径等价 "/"。
    let root = send_raw(port, "GET", "/", "", "");
    assert_eq!(root.status, 200);
    assert_eq!(root.body, "root");
    let root_with_query = send_raw(port, "GET", "/?a=1", "", "");
    assert_eq!(root_with_query.status, 200);
    assert_eq!(root_with_query.body, "root");
    // 404 的 path 为纯路径（忽略 query）。
    let missing = send_raw(port, "GET", "/nope?q=1", "", "");
    assert_eq!(
        missing.body,
        "{\"error\":\"no mock route\",\"method\":\"GET\",\"path\":\"/nope\"}"
    );
}
