use apilogue_grpc::{
    GrpcCallConfig, GrpcCallKind, GrpcCommand, GrpcCompression, GrpcEndpoint, GrpcEvent, GrpcSchema,
    decode_message, encode_message, example_json, load_proto_schema, reflection_fetch_schema,
    schema_from_proto_text, start_call, status_code_name,
};
use bytes::Bytes;
use http::{HeaderMap, HeaderValue, Request, Response};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

const DEMO_PROTO: &str = r#"
syntax = "proto3";
package demo;

import "google/protobuf/timestamp.proto";
import "google/protobuf/duration.proto";
import "google/protobuf/struct.proto";

enum Status {
  STATUS_UNSPECIFIED = 0;
  ACTIVE = 1;
  ARCHIVED = 2;
}

message Nested {
  string note = 1;
}

message EchoRequest {
  string message = 1;
  int32 count = 2;
  int64 big = 3;
  uint64 ubig = 4;
  sint32 zig = 5;
  repeated int32 numbers = 6;
  repeated string tags = 7;
  map<string, int32> scores = 8;
  Status status = 9;
  bytes payload = 10;
  google.protobuf.Timestamp created_at = 11;
  google.protobuf.Duration ttl = 12;
  google.protobuf.Struct extra = 13;
  oneof contact {
    string email = 14;
    string phone = 15;
  }
  Nested nested = 16;
  optional string note = 17 [json_name = "noteText"];
  fixed64 fixed = 18;
  bool flag = 19;
}

message EchoReply {
  string message = 1;
  repeated string items = 2;
}

message EchoSummary {
  int32 total = 1;
  repeated string messages = 2;
}

service Echo {
  rpc Say(EchoRequest) returns (EchoReply);
  rpc Watch(EchoRequest) returns (stream EchoReply);
  rpc Upload(stream EchoRequest) returns (EchoSummary);
  rpc Chat(stream EchoRequest) returns (stream EchoReply);
}
"#;

fn demo_schema() -> GrpcSchema {
    schema_from_proto_text("demo.proto", DEMO_PROTO).unwrap()
}

#[test]
fn proto_parser_registers_methods_and_examples() {
    let schema = demo_schema();
    let methods = schema.methods();
    assert_eq!(methods.len(), 4);
    let kinds: Vec<GrpcCallKind> = methods.iter().map(|m| m.kind).collect();
    assert!(kinds.contains(&GrpcCallKind::Unary));
    assert!(kinds.contains(&GrpcCallKind::ServerStreaming));
    assert!(kinds.contains(&GrpcCallKind::ClientStreaming));
    assert!(kinds.contains(&GrpcCallKind::BidiStreaming));
    let say = schema.method_by_path("/demo.Echo/Say").unwrap();
    assert_eq!(say.input_type, "demo.EchoRequest");
    assert_eq!(say.output_type, "demo.EchoReply");
    let example = example_json(&schema, "/demo.Echo/Say").unwrap();
    assert_eq!(example["message"], "");
    assert_eq!(example["status"], "STATUS_UNSPECIFIED");
    assert_eq!(example["nested"]["note"], "");
    assert_eq!(example["scores"], json!({}));
    assert_eq!(example["numbers"], json!([]));
}

#[test]
fn proto_field_json_mapping_roundtrips() {
    let schema = demo_schema();
    let input = json!({
        "message": "hello",
        "count": 3,
        "big": "-9007199254740991",
        "ubig": "18446744073709551615",
        "zig": -12,
        "numbers": [1, -2, 3],
        "tags": ["a", "b"],
        "scores": {"x": 1, "y": 2},
        "status": "ACTIVE",
        "payload": "aGVsbG8=",
        "createdAt": "2027-01-01T10:20:30.500Z",
        "ttl": "1.5s",
        "extra": {"ok": true, "n": 1.25, "list": [null, "v"]},
        "email": "a@example.com",
        "nested": {"note": "inner"},
        "noteText": "explicit json_name",
        "fixed": "123456789",
        "flag": true
    });
    let bytes = encode_message(&schema, "demo.EchoRequest", &input, 0).unwrap();
    let decoded = decode_message(&schema, "demo.EchoRequest", &bytes).unwrap();
    assert_eq!(decoded["message"], "hello");
    assert_eq!(decoded["count"], 3);
    assert_eq!(decoded["big"], "-9007199254740991");
    assert_eq!(decoded["ubig"], "18446744073709551615");
    assert_eq!(decoded["zig"], -12);
    assert_eq!(decoded["numbers"], json!([1, -2, 3]));
    assert_eq!(decoded["tags"], json!(["a", "b"]));
    assert_eq!(decoded["scores"], json!({"x": 1, "y": 2}));
    assert_eq!(decoded["status"], "ACTIVE");
    assert_eq!(decoded["payload"], "aGVsbG8=");
    assert_eq!(decoded["createdAt"], "2027-01-01T10:20:30.500Z");
    assert_eq!(decoded["ttl"], "1.5s");
    assert_eq!(decoded["extra"], json!({"ok": true, "n": 1.25, "list": [null, "v"]}));
    assert_eq!(decoded["email"], "a@example.com");
    assert_eq!(decoded["nested"], json!({"note": "inner"}));
    assert_eq!(decoded["noteText"], "explicit json_name");
    assert_eq!(decoded["fixed"], "123456789");
    assert_eq!(decoded["flag"], true);

    // Unknown field / invalid enum should be surfaced instead of ignored.
    assert!(encode_message(&schema, "demo.EchoRequest", &json!({"nope": 1}), 0).is_err());
    assert!(encode_message(&schema, "demo.EchoRequest", &json!({"status": "BOGUS"}), 0).is_err());
    // Proto field name is accepted as input alias too.
    let bytes = encode_message(&schema, "demo.EchoRequest", &json!({"note": "alias"}), 0).unwrap();
    let decoded = decode_message(&schema, "demo.EchoRequest", &bytes).unwrap();
    assert_eq!(decoded["noteText"], "alias");
}

#[test]
fn proto_imports_resolve_from_import_paths_and_report_missing() {
    let dir = std::env::temp_dir().join(format!(
        "apilogue-grpc-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let proto_dir = dir.join("protos");
    let common_dir = dir.join("common");
    std::fs::create_dir_all(&proto_dir).unwrap();
    std::fs::create_dir_all(&common_dir).unwrap();
    std::fs::write(
        common_dir.join("common.proto"),
        "syntax = \"proto3\"; package common; message Page { int32 size = 1; }",
    )
    .unwrap();
    std::fs::write(
        proto_dir.join("api.proto"),
        r#"syntax = "proto3";
package api;
import "common.proto";
message Req { common.Page page = 1; }
message Resp { string ok = 1; }
service Api { rpc Get(Req) returns (Resp); }
"#,
    )
    .unwrap();
    let schema = load_proto_schema(&proto_dir.join("api.proto"), &[common_dir.clone()]).unwrap();
    let method = schema.method_by_path("/api.Api/Get").unwrap();
    assert_eq!(method.input_type, "api.Req");
    assert!(schema.messages.contains_key("common.Page"));
    assert_eq!(
        schema.methods()[0].kind,
        GrpcCallKind::Unary
    );
    // Without import path the import cannot be resolved.
    let err = load_proto_schema(&proto_dir.join("api.proto"), &[]).unwrap_err();
    assert!(err.to_string().contains("common.proto"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn status_code_names_are_stable() {
    assert_eq!(status_code_name(0), "OK");
    assert_eq!(status_code_name(4), "DEADLINE_EXCEEDED");
    assert_eq!(status_code_name(12), "UNIMPLEMENTED");
    assert_eq!(status_code_name(99), "UNKNOWN_STATUS");
}

/* ------------------------- in-process h2 mock server ---------------------- */

fn varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8 & 0x7f) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
fn pb_varint(field: u32, value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    varint(((field as u64) << 3) | 0, &mut out);
    varint(value, &mut out);
    out
}
fn pb_bytes(field: u32, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    varint(((field as u64) << 3) | 2, &mut out);
    varint(bytes.len() as u64, &mut out);
    out.extend_from_slice(bytes);
    out
}
fn pb_str(field: u32, text: &str) -> Vec<u8> {
    pb_bytes(field, text.as_bytes())
}
fn grpc_frame(payload: &[u8]) -> Bytes {
    let mut out = vec![0u8];
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    Bytes::from(out)
}

fn encode_test_compressed(encoding: &str, bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    match encoding {
        "gzip" => {
            let mut encoder =
                flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        "deflate" => {
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        "zstd" => zstd::stream::encode_all(bytes, 3).unwrap(),
        "snappy" | "x-snappy" => snap::raw::Encoder::new().compress_vec(bytes).unwrap(),
        other => panic!("unsupported test encoding {other}"),
    }
}

fn decode_test_compressed(encoding: &str, bytes: &[u8]) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    match encoding {
        "gzip" | "x-gzip" => {
            flate2::read::GzDecoder::new(bytes)
                .read_to_end(&mut out)
                .unwrap();
        }
        "deflate" | "zlib" => {
            if flate2::read::ZlibDecoder::new(bytes)
                .read_to_end(&mut out)
                .is_err()
            {
                out.clear();
                flate2::read::DeflateDecoder::new(bytes)
                    .read_to_end(&mut out)
                    .unwrap();
            }
        }
        "zstd" => {
            out = zstd::stream::decode_all(bytes).unwrap();
        }
        "snappy" | "x-snappy" => {
            out = snap::raw::Decoder::new().decompress_vec(bytes).unwrap();
        }
        other => panic!("unsupported test encoding {other}"),
    }
    out
}

fn grpc_frame_encoded(payload: &[u8], encoding: Option<&str>) -> Bytes {
    let Some(encoding) = encoding else {
        return grpc_frame(payload);
    };
    let compressed = encode_test_compressed(encoding, payload);
    let mut out = vec![1u8];
    out.extend_from_slice(&(compressed.len() as u32).to_be_bytes());
    out.extend_from_slice(&compressed);
    Bytes::from(out)
}
fn ok_trailers() -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert("grpc-status", HeaderValue::from_static("0"));
    h
}

fn descriptor_bytes() -> Vec<u8> {
    // FileDescriptorProto: name, package, message_type E(req), message_type R(reply), service Echo
    let field = |name: &str, number: u32, type_num: u32, label: u32, type_name: Option<&str>| {
        let mut out = Vec::new();
        out.extend(pb_str(1, name));
        out.extend(pb_varint(3, number as u64));
        out.extend(pb_varint(4, label as u64));
        out.extend(pb_varint(5, type_num as u64));
        if let Some(tn) = type_name {
            out.extend(pb_str(6, tn));
        }
        out
    };
    let mut req = pb_str(1, "EchoRequest");
    req.extend(pb_bytes(2, &field("message", 1, 9, 1, None)));
    req.extend(pb_bytes(2, &field("count", 2, 5, 1, None)));
    let mut reply = pb_str(1, "EchoReply");
    reply.extend(pb_bytes(2, &field("message", 1, 9, 1, None)));
    reply.extend(pb_bytes(2, &field("items", 2, 9, 3, None)));
    let mut method = pb_str(1, "Say");
    method.extend(pb_str(2, ".demo.EchoRequest"));
    method.extend(pb_str(3, ".demo.EchoReply"));
    let mut service = pb_str(1, "Echo");
    service.extend(pb_bytes(2, &method));
    let mut fd = pb_str(1, "demo_simple.proto");
    fd.extend(pb_str(2, "demo"));
    fd.extend(pb_bytes(4, &req));
    fd.extend(pb_bytes(4, &reply));
    fd.extend(pb_bytes(6, &service));
    fd
}

fn reflection_response(field_request: u32, value: &str) -> Vec<u8> {
    if field_request == 7 {
        let service = pb_bytes(1, &pb_str(1, "demo.Echo"));
        pb_bytes(6, &service)
    } else if field_request == 4 {
        pb_bytes(4, &pb_bytes(1, &descriptor_bytes()))
    } else {
        pb_bytes(
            7,
            &[pb_varint(1, 5), pb_str(2, "not found")].concat(),
        )
    }
}

fn spawn_mock_server() -> (String, std::thread::JoinHandle<()>) {
    let (addr_tx, addr_rx) = mpsc::channel::<String>();
    let handle = std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let _ = addr_tx.send(format!("127.0.0.1:{}", addr.port()));
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(async move {
                    let mut conn = h2::server::handshake(tcp).await.unwrap();
                    while let Some(Ok((req, respond))) = conn.accept().await {
                        tokio::spawn(handle_request(req, respond));
                    }
                });
            }
        });
    });
    let addr = addr_rx.recv().unwrap();
    (addr, handle)
}

async fn read_frames_encoded(
    body: &mut h2::RecvStream,
    encoding: Option<&str>,
) -> Vec<Vec<u8>> {
    let mut buf = Vec::new();
    let mut out = Vec::new();
    while let Some(chunk) = body.data().await {
        let Ok(chunk) = chunk else { break };
        let _ = body.flow_control().release_capacity(chunk.len());
        buf.extend_from_slice(&chunk);
        while buf.len() >= 5 {
            let flag = buf[0];
            let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
            if buf.len() < 5 + len {
                break;
            }
            let payload = buf[5..5 + len].to_vec();
            buf.drain(..5 + len);
            if flag == 1 {
                out.push(decode_test_compressed(
                    encoding.expect("compressed request requires grpc-encoding header"),
                    &payload,
                ));
            } else {
                out.push(payload);
            }
        }
    }
    out
}

async fn read_frames(body: &mut h2::RecvStream) -> Vec<Vec<u8>> {
    read_frames_encoded(body, None).await
}

async fn respond_grpc(
    respond: h2::server::SendResponse<Bytes>,
    messages: Vec<Vec<u8>>,
    status: u32,
    message: &str,
    details: Option<Vec<u8>>,
) {
    respond_grpc_encoded(respond, messages, status, message, details, None).await;
}

async fn respond_grpc_encoded(
    mut respond: h2::server::SendResponse<Bytes>,
    messages: Vec<Vec<u8>>,
    status: u32,
    message: &str,
    details: Option<Vec<u8>>,
    encoding: Option<&str>,
) {
    let mut response = Response::builder()
        .status(200)
        .header("content-type", "application/grpc+proto")
        .body(())
        .unwrap();
    if let Some(encoding) = encoding {
        response
            .headers_mut()
            .insert("grpc-encoding", HeaderValue::from_str(encoding).unwrap());
    }
    if status != 0 && messages.is_empty() && details.is_none() {
        // Trailers-only response.
        let headers = response.headers_mut();
        headers.insert("grpc-status", HeaderValue::from_str(&status.to_string()).unwrap());
        if !message.is_empty() {
            headers.insert("grpc-message", HeaderValue::from_str(message).unwrap());
        }
        let _ = respond.send_response(response, true);
        return;
    }
    let mut stream = respond.send_response(response, false).unwrap();
    for msg in messages {
        let _ = stream.send_data(grpc_frame_encoded(&msg, encoding), false);
    }
    let mut trailers = HeaderMap::new();
    trailers.insert("grpc-status", HeaderValue::from_str(&status.to_string()).unwrap());
    if !message.is_empty() {
        trailers.insert("grpc-message", HeaderValue::from_str(message).unwrap());
    }
    if let Some(d) = details {
        trailers.insert(
            "grpc-status-details-bin",
            HeaderValue::from_str(&base64_encode(&d)).unwrap(),
        );
    }
    let _ = stream.send_trailers(trailers);
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

async fn handle_request(
    req: Request<h2::RecvStream>,
    mut respond: h2::server::SendResponse<Bytes>,
) {
    let path = req.uri().path().to_string();
    let headers: HashMap<String, String> = req
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                String::from_utf8_lossy(v.as_bytes()).to_string(),
            )
        })
        .collect();
    let mut body = req.into_body();
    let schema = demo_schema();
    if path.ends_with("/ServerReflectionInfo") {
        let frames = read_frames(&mut body).await;
        let mut responses = Vec::new();
        for frame in frames {
            let mut pos = 0usize;
            let mut field = 0u32;
            let mut value = String::new();
            while pos < frame.len() {
                let (tag, adv) = read_varint_slice(&frame[pos..]);
                pos += adv;
                let wire = tag & 7;
                let num = (tag >> 3) as u32;
                if wire == 2 {
                    let (len, adv2) = read_varint_slice(&frame[pos..]);
                    pos += adv2;
                    let end = (pos + len as usize).min(frame.len());
                    if num == 7 || num == 4 {
                        field = num;
                        value = String::from_utf8_lossy(&frame[pos..end]).to_string();
                    }
                    pos = end;
                } else {
                    break;
                }
            }
            responses.push(reflection_response(field, &value));
        }
        let mut response = Response::builder()
            .status(200)
            .header("content-type", "application/grpc")
            .body(())
            .unwrap();
        let mut stream = respond.send_response(response, false).unwrap();
        for r in responses {
            let _ = stream.send_data(grpc_frame(&r), false);
        }
        let _ = stream.send_trailers(ok_trailers());
        return;
    }
    match path.as_str() {
        "/demo.Echo/Say" => {
            let request_encoding = headers.get("grpc-encoding").cloned();
            let frames =
                read_frames_encoded(&mut body, request_encoding.as_deref()).await;
            let req_msg = frames
                .first()
                .map(|b| decode_message(&schema, "demo.EchoRequest", b).unwrap())
                .unwrap_or(Value::Null);
            let message = req_msg.get("message").and_then(|v| v.as_str()).unwrap_or("");
            if message == "fail" {
                let error_info = pb_str(1, "BAD_REQUEST") // reason
                    .into_iter()
                    .chain(pb_str(2, "demo"))
                    .collect::<Vec<u8>>();
                let any = pb_str(1, "type.googleapis.com/google.rpc.ErrorInfo")
                    .into_iter()
                    .chain(pb_bytes(2, &error_info))
                    .collect::<Vec<u8>>();
                let details = pb_varint(1, 3)
                    .into_iter()
                    .chain(pb_str(2, "bad input"))
                    .chain(pb_bytes(3, &any))
                    .collect::<Vec<u8>>();
                respond_grpc(respond, vec![], 3, "bad%20input", Some(details)).await;
                return;
            }
            if message == "hang" {
                tokio::time::sleep(Duration::from_millis(400)).await;
                respond_grpc(respond, vec![], 0, "", None).await;
                return;
            }
            let mut reply_message = message.to_string();
            if let Some(encoding) = &request_encoding {
                reply_message.push_str(&format!("|reqenc={encoding}"));
            }
            if let Some(auth) = headers.get("authorization") {
                reply_message.push_str(&format!("|auth={auth}"));
            }
            if let Some(bin) = headers.get("trace-bin") {
                reply_message.push_str(&format!("|bin={bin}"));
            }
            let reply = encode_message(
                &schema,
                "demo.EchoReply",
                &json!({"message": reply_message}),
                0,
            )
            .unwrap();
            let response_encoding = if reply_message.contains("resp-gzip") {
                Some("gzip")
            } else if reply_message.contains("resp-deflate") {
                Some("deflate")
            } else if reply_message.contains("resp-zstd") {
                Some("zstd")
            } else if reply_message.contains("resp-snappy") {
                Some("snappy")
            } else {
                None
            };
            respond_grpc_encoded(respond, vec![reply], 0, "", None, response_encoding).await;
        }
        "/demo.Echo/Watch" => {
            let frames = read_frames(&mut body).await;
            let req_msg = frames
                .first()
                .map(|b| decode_message(&schema, "demo.EchoRequest", b).unwrap())
                .unwrap_or(Value::Null);
            let base = req_msg.get("message").and_then(|v| v.as_str()).unwrap_or("");
            let replies: Vec<Vec<u8>> = (0..2)
                .map(|i| {
                    encode_message(
                        &schema,
                        "demo.EchoReply",
                        &json!({"message": format!("{base}-{i}"), "items": [format!("{i}")]}),
                        0,
                    )
                    .unwrap()
                })
                .collect();
            respond_grpc(respond, replies, 0, "", None).await;
        }
        "/demo.Echo/Upload" => {
            let frames = read_frames(&mut body).await;
            let messages: Vec<String> = frames
                .iter()
                .filter_map(|b| decode_message(&schema, "demo.EchoRequest", b).ok())
                .filter_map(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_string))
                .collect();
            let reply = encode_message(
                &schema,
                "demo.EchoSummary",
                &json!({"total": messages.len(), "messages": messages}),
                0,
            )
            .unwrap();
            respond_grpc(respond, vec![reply], 0, "", None).await;
        }
        "/demo.Echo/Chat" => {
            let response = Response::builder()
                .status(200)
                .header("content-type", "application/grpc+proto")
                .body(())
                .unwrap();
            let mut stream = respond.send_response(response, false).unwrap();
            let mut buf = Vec::new();
            while let Some(chunk) = body.data().await {
                let Ok(chunk) = chunk else { break };
                let _ = body.flow_control().release_capacity(chunk.len());
                buf.extend_from_slice(&chunk);
                while buf.len() >= 5 {
                    let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
                    if buf.len() < 5 + len {
                        break;
                    }
                    let payload = buf[5..5 + len].to_vec();
                    buf.drain(..5 + len);
                    let req_msg = decode_message(&schema, "demo.EchoRequest", &payload).unwrap();
                    let message = req_msg.get("message").and_then(|v| v.as_str()).unwrap_or("");
                    let reply = encode_message(
                        &schema,
                        "demo.EchoReply",
                        &json!({"message": format!("echo:{message}")}),
                        0,
                    )
                    .unwrap();
                    let _ = stream.send_data(grpc_frame(&reply), false);
                }
            }
            let _ = stream.send_trailers(ok_trailers());
        }
        _ => {
            respond_grpc(respond, vec![], 12, "unimplemented", None).await;
        }
    }
}

fn read_varint_slice(bytes: &[u8]) -> (u64, usize) {
    let mut result = 0u64;
    let mut shift = 0;
    for (i, b) in bytes.iter().enumerate() {
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 {
            return (result, i + 1);
        }
        shift += 7;
    }
    (result, bytes.len())
}

fn endpoint(addr: &str) -> GrpcEndpoint {
    GrpcEndpoint {
        target: addr.to_string(),
        tls: false,
        verify_tls: false,
        default_deadline_ms: 3000,
        ..Default::default()
    }
}

fn collect_until_status(
    rx: &mpsc::Receiver<GrpcEvent>,
    timeout_ms: u64,
) -> (Vec<Vec<u8>>, apilogue_grpc::GrpcStatus, Vec<String>) {
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    let mut messages = Vec::new();
    let mut errors = Vec::new();
    while std::time::Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(GrpcEvent::Message { bytes }) => messages.push(bytes),
            Ok(GrpcEvent::Error { message }) => errors.push(message),
            Ok(GrpcEvent::Status { status }) => return (messages, status, errors),
            Ok(GrpcEvent::Headers { .. }) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => break,
        }
    }
    panic!("timed out waiting for gRPC status (messages={messages:?} errors={errors:?})");
}

#[test]
fn unary_server_client_bidi_calls_and_metadata_work() {
    let (addr, _server) = spawn_mock_server();
    let schema = std::sync::Arc::new(demo_schema());
    let ep = endpoint(&addr);

    // Unary.
    let req = encode_message(&schema, "demo.EchoRequest", &json!({"message": "hi"}), 0).unwrap();
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![],
            initial_message: Some(req.clone()),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (msgs, status, errors) = collect_until_status(&rx, 5000);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(status.is_ok(), "{status:?}");
    assert_eq!(msgs.len(), 1);
    let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    assert_eq!(reply["message"], "hi");

    // Metadata (normal + -bin raw text -> base64).
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![
                ("authorization".into(), "Bearer test".into()),
                ("trace-bin".into(), "hello".into()),
            ],
            initial_message: Some(req.clone()),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (msgs, status, _) = collect_until_status(&rx, 5000);
    assert!(status.is_ok(), "{status:?}");
    let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    assert_eq!(reply["message"], "hi|auth=Bearer test|bin=aGVsbG8=");

    // Server streaming.
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Watch".into(),
            request_streaming: false,
            response_streaming: true,
            metadata: vec![],
            initial_message: Some(req.clone()),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (msgs, status, _) = collect_until_status(&rx, 5000);
    assert!(status.is_ok(), "{status:?}");
    assert_eq!(msgs.len(), 2);
    let first = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    let second = decode_message(&schema, "demo.EchoReply", &msgs[1]).unwrap();
    assert_eq!(first["message"], "hi-0");
    assert_eq!(second["message"], "hi-1");

    // Client streaming.
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Upload".into(),
            request_streaming: true,
            response_streaming: false,
            metadata: vec![],
            initial_message: None,
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    for msg in ["one", "two"] {
        let bytes = encode_message(&schema, "demo.EchoRequest", &json!({"message": msg}), 0)
            .unwrap();
        cmd.send(GrpcCommand::Send { bytes }).unwrap();
    }
    cmd.send(GrpcCommand::HalfClose).unwrap();
    let (msgs, status, _) = collect_until_status(&rx, 5000);
    assert!(status.is_ok(), "{status:?}");
    assert_eq!(msgs.len(), 1);
    let summary = decode_message(&schema, "demo.EchoSummary", &msgs[0]).unwrap();
    assert_eq!(summary["total"], 2);
    assert_eq!(summary["messages"], json!(["one", "two"]));

    // Bidi streaming.
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Chat".into(),
            request_streaming: true,
            response_streaming: true,
            metadata: vec![],
            initial_message: None,
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    let m1 = encode_message(&schema, "demo.EchoRequest", &json!({"message": "a"}), 0).unwrap();
    cmd.send(GrpcCommand::Send { bytes: m1 }).unwrap();
    let m2 = encode_message(&schema, "demo.EchoRequest", &json!({"message": "b"}), 0).unwrap();
    cmd.send(GrpcCommand::Send { bytes: m2 }).unwrap();
    cmd.send(GrpcCommand::HalfClose).unwrap();
    let (msgs, status, _) = collect_until_status(&rx, 5000);
    assert!(status.is_ok(), "{status:?}");
    assert_eq!(msgs.len(), 2);
    let a = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    let b = decode_message(&schema, "demo.EchoReply", &msgs[1]).unwrap();
    assert_eq!(a["message"], "echo:a");
    assert_eq!(b["message"], "echo:b");
}

#[test]
fn compression_roundtrips_request_and_response_gzip_deflate_zstd_and_snappy() {
    let (addr, _server) = spawn_mock_server();
    let schema = std::sync::Arc::new(demo_schema());
    let ep = endpoint(&addr);

    for (compression, id) in [
        (GrpcCompression::Gzip, "gzip"),
        (GrpcCompression::Deflate, "deflate"),
        (GrpcCompression::Zstd, "zstd"),
        (GrpcCompression::Snappy, "snappy"),
    ] {
        let req = encode_message(
            &schema,
            "demo.EchoRequest",
            &json!({"message": "compressed-request"}),
            0,
        )
        .unwrap();
        let (cmd, rx) = start_call(
            ep.clone(),
            GrpcCallConfig {
                method_path: "/demo.Echo/Say".into(),
                request_streaming: false,
                response_streaming: false,
                metadata: vec![],
                initial_message: Some(req),
                deadline_ms: 3000,
                schema: Some(schema.clone()),
                compression,
            },
        )
        .unwrap();
        drop(cmd);
        let (msgs, status, errors) = collect_until_status(&rx, 5000);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(status.is_ok(), "{status:?}");
        let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
        assert_eq!(
            reply["message"],
            format!("compressed-request|reqenc={id}")
        );
    }

    for message in ["resp-gzip", "resp-deflate", "resp-zstd", "resp-snappy"] {
        let req = encode_message(
            &schema,
            "demo.EchoRequest",
            &json!({"message": message}),
            0,
        )
        .unwrap();
        let (cmd, rx) = start_call(
            ep.clone(),
            GrpcCallConfig {
                method_path: "/demo.Echo/Say".into(),
                request_streaming: false,
                response_streaming: false,
                metadata: vec![],
                initial_message: Some(req),
                deadline_ms: 3000,
                schema: Some(schema.clone()),
                compression: GrpcCompression::None,
            },
        )
        .unwrap();
        drop(cmd);
        let (msgs, status, errors) = collect_until_status(&rx, 5000);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(status.is_ok(), "{status:?}");
        let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
        assert_eq!(reply["message"], message);
    }
}

#[test]
fn error_details_and_deadline_are_reported() {
    let (addr, _server) = spawn_mock_server();
    let schema = std::sync::Arc::new(demo_schema());
    let ep = endpoint(&addr);
    let req = encode_message(&schema, "demo.EchoRequest", &json!({"message": "fail"}), 0).unwrap();
    let (cmd, rx) = start_call(
        ep.clone(),
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![],
            initial_message: Some(req),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (_, status, errors) = collect_until_status(&rx, 5000);
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(status.code, 3);
    assert_eq!(status.name, "INVALID_ARGUMENT");
    assert_eq!(status.message, "bad input");
    let details = status.details.expect("status details");
    let list = details["details"].as_array().unwrap();
    assert_eq!(list[0]["reason"], "BAD_REQUEST");
    assert_eq!(list[0]["domain"], "demo");
    assert_eq!(
        list[0]["@type"],
        "type.googleapis.com/google.rpc.ErrorInfo"
    );

    let hang = encode_message(&schema, "demo.EchoRequest", &json!({"message": "hang"}), 0).unwrap();
    let (cmd, rx) = start_call(
        ep,
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![],
            initial_message: Some(hang),
            deadline_ms: 80,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (_, status, _) = collect_until_status(&rx, 3000);
    assert_eq!(status.code, 4);
    assert_eq!(status.name, "DEADLINE_EXCEEDED");
}

#[test]
fn server_reflection_lists_services_and_loads_schema() {
    let (addr, _server) = spawn_mock_server();
    let ep = endpoint(&addr);
    let schema = reflection_fetch_schema(&ep).unwrap();
    assert!(schema.services.contains_key("demo.Echo"));
    let methods = schema.methods();
    assert_eq!(methods.len(), 1);
    assert_eq!(methods[0].full_path, "/demo.Echo/Say");
    assert_eq!(methods[0].input_type, "demo.EchoRequest");
    assert_eq!(methods[0].output_type, "demo.EchoReply");

    // Use the reflected schema for an actual call.
    let schema = std::sync::Arc::new(schema);
    let req = encode_message(&schema, "demo.EchoRequest", &json!({"message": "reflect"}), 0).unwrap();
    let (cmd, rx) = start_call(
        ep,
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![],
            initial_message: Some(req),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (msgs, status, _) = collect_until_status(&rx, 5000);
    assert!(status.is_ok(), "{status:?}");
    let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    assert_eq!(reply["message"], "reflect");
}

fn spawn_http_connect_proxy(upstream_addr: String) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (client, _) = listener.accept().unwrap();
        let mut reader = client.try_clone().unwrap();
        let mut header = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            if std::io::Read::read_exact(&mut reader, &mut byte).is_err() {
                return;
            }
            header.push(byte[0]);
            if header.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let text = String::from_utf8_lossy(&header);
        assert!(
            text.starts_with(&format!("CONNECT {upstream_addr} HTTP/1.1")),
            "{text}"
        );
        let upstream = std::net::TcpStream::connect(&upstream_addr).unwrap();
        let mut client_write = client.try_clone().unwrap();
        std::io::Write::write_all(
            &mut client_write,
            b"HTTP/1.1 200 Connection Established\r\n\r\n",
        )
        .unwrap();
        let mut upstream_read = upstream.try_clone().unwrap();
        let mut upstream_write = upstream;
        let mut client_read = client;
        let copy_up = std::thread::spawn(move || {
            let _ = std::io::copy(&mut client_read, &mut upstream_write);
        });
        let _ = std::io::copy(&mut upstream_read, &mut client_write);
        let _ = copy_up.join();
    });
    addr
}

#[test]
fn unary_call_tunnels_through_http_connect_proxy() {
    let (addr, _server) = spawn_mock_server();
    let proxy_addr = spawn_http_connect_proxy(addr.clone());
    let schema = std::sync::Arc::new(demo_schema());
    let request = encode_message(
        &schema,
        "demo.EchoRequest",
        &json!({"message": "through-proxy"}),
        0,
    )
    .unwrap();
    let mut ep = endpoint(&addr);
    ep.proxy = Some(format!("http://{proxy_addr}"));
    let (cmd, rx) = start_call(
        ep,
        GrpcCallConfig {
            method_path: "/demo.Echo/Say".into(),
            request_streaming: false,
            response_streaming: false,
            metadata: vec![],
            initial_message: Some(request),
            deadline_ms: 3000,
            schema: Some(schema.clone()),
            compression: GrpcCompression::None,
        },
    )
    .unwrap();
    drop(cmd);
    let (msgs, status, errors) = collect_until_status(&rx, 5000);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(status.is_ok(), "{status:?}");
    let reply = decode_message(&schema, "demo.EchoReply", &msgs[0]).unwrap();
    assert_eq!(reply["message"], "through-proxy");
}
