use apilogue_socketio::{SocketIoClient, SocketIoConnectOptions, SocketIoError, SocketIoEvent};
use serde_json::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn read_http_upgrade(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    loop {
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8(head).unwrap()
}

fn write_server_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
    let mut frame = vec![0x80 | opcode];
    if payload.len() <= 125 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= u16::MAX as usize {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    stream.write_all(&frame).unwrap();
    stream.flush().unwrap();
}

fn write_server_text(stream: &mut TcpStream, text: &str) {
    write_server_frame(stream, 0x1, text.as_bytes());
}

fn write_server_binary(stream: &mut TcpStream, bytes: &[u8]) {
    write_server_frame(stream, 0x2, bytes);
}

fn read_client_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut h = [0u8; 2];
    stream.read_exact(&mut h).unwrap();
    let opcode = h[0] & 0x0f;
    let masked = h[1] & 0x80 != 0;
    let mut len = (h[1] & 0x7f) as usize;
    if len == 126 {
        let mut b = [0u8; 2];
        stream.read_exact(&mut b).unwrap();
        len = u16::from_be_bytes(b) as usize;
    } else if len == 127 {
        let mut b = [0u8; 8];
        stream.read_exact(&mut b).unwrap();
        len = u64::from_be_bytes(b) as usize;
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).unwrap();
    }
    let mut payload = vec![0u8; len];
    stream.read_exact(&mut payload).unwrap();
    if masked {
        for (idx, b) in payload.iter_mut().enumerate() {
            *b ^= mask[idx % 4];
        }
    }
    (opcode, payload)
}

fn handshake(stream: &mut TcpStream) -> String {
    let request = read_http_upgrade(stream);
    let key = request
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("sec-websocket-key") {
                Some(value.trim().to_string())
            } else {
                None
            }
        })
        .unwrap();
    let accept = apilogue_websocket::accept_key(&key);
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    stream.write_all(response.as_bytes()).unwrap();
    stream.flush().unwrap();
    key
}

fn poll_until<F>(client: &mut SocketIoClient, mut predicate: F) -> SocketIoEvent
where
    F: FnMut(&SocketIoEvent) -> bool,
{
    for _ in 0..60 {
        if let Some(event) = client.poll().unwrap() {
            if predicate(&event) {
                return event;
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
    panic!("expected Socket.IO event not received");
}

#[test]
fn connect_emit_receive_ping_and_ack_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        handshake(&mut stream);
        write_server_text(
            &mut stream,
            "0{\"sid\":\"engine-1\",\"upgrades\":[],\"pingInterval\":25000,\"pingTimeout\":20000,\"maxPayload\":1000000}",
        );
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(String::from_utf8(payload).unwrap(), "40{\"token\":\"abc\"}");
        write_server_text(&mut stream, "40{\"sid\":\"sock-1\"}");

        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(
            String::from_utf8(payload).unwrap(),
            "42[\"chat\",\"hello\",1]"
        );

        write_server_text(&mut stream, "42[\"reply\",{\"ok\":true}]");
        write_server_text(&mut stream, "421[\"asked\",\"x\"]");
        write_server_text(&mut stream, "431[\"done\"]");
        write_server_text(&mut stream, "2");
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(String::from_utf8(payload).unwrap(), "3");

        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(String::from_utf8(payload).unwrap(), "41");
    });

    let mut client = SocketIoClient::connect(&SocketIoConnectOptions {
        url: format!("http://{addr}"),
        auth_json: "{\"token\":\"abc\"}".into(),
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(client.sid(), "sock-1");
    assert_eq!(client.namespace(), "/");
    assert_eq!(client.engine_sid(), Some("engine-1"));

    client
        .emit("chat", &[json!("hello"), json!(1)])
        .unwrap();
    match poll_until(&mut client, |e| {
        matches!(e, SocketIoEvent::Event { name, .. } if name.as_str() == "reply")
    }) {
        SocketIoEvent::Event { name, args, ack_id } => {
            assert_eq!(name, "reply");
            assert_eq!(args, vec![json!({"ok": true})]);
            assert_eq!(ack_id, None);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| {
        matches!(e, SocketIoEvent::Event { name, .. } if name.as_str() == "asked")
    }) {
        SocketIoEvent::Event { name, args, ack_id } => {
            assert_eq!(name, "asked");
            assert_eq!(args, vec![json!("x")]);
            assert_eq!(ack_id, Some(1));
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Ack { .. })) {
        SocketIoEvent::Ack { id, args } => {
            assert_eq!(id, 1);
            assert_eq!(args, vec![json!("done")]);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Pong)) {
        SocketIoEvent::Pong => {}
        other => panic!("unexpected event: {other:?}"),
    }
    client.disconnect().unwrap();
    broker.join().unwrap();
}

#[test]
fn connect_error_and_custom_namespace_are_handled() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        handshake(&mut stream);
        write_server_text(&mut stream, "0{\"sid\":\"e1\",\"pingInterval\":25000}");
        let (_, payload) = read_client_frame(&mut stream);
        assert_eq!(String::from_utf8(payload).unwrap(), "40");
        write_server_text(&mut stream, "44{\"message\":\"unauthorized\"}");

        let (mut stream2, _) = listener.accept().unwrap();
        stream2
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        handshake(&mut stream2);
        write_server_text(&mut stream2, "0{\"sid\":\"e2\"}");
        let (_, payload) = read_client_frame(&mut stream2);
        assert_eq!(String::from_utf8(payload).unwrap(), "40/admin,");
        write_server_text(&mut stream2, "40/admin,{\"sid\":\"admin-1\"}");
    });

    let err = match SocketIoClient::connect(&SocketIoConnectOptions {
        url: format!("http://{addr}"),
        read_timeout_ms: 100,
        ..Default::default()
    }) {
        Ok(_) => panic!("connect should fail"),
        Err(err) => err,
    };
    match &err {
        SocketIoError::ConnectError(message) => assert_eq!(message, "unauthorized"),
        other => panic!("unexpected error: {other:?}"),
    }
    assert!(err.to_string().contains("unauthorized"));

    let client = SocketIoClient::connect(&SocketIoConnectOptions {
        url: format!("http://{addr}"),
        namespace: "admin".into(),
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(client.namespace(), "/admin");
    assert_eq!(client.sid(), "admin-1");
    broker.join().unwrap();
}

#[test]
fn binary_events_and_binary_ack_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        handshake(&mut stream);
        write_server_text(&mut stream, "0{\"sid\":\"engine-bin\"}");
        let (_, payload) = read_client_frame(&mut stream);
        assert_eq!(String::from_utf8(payload).unwrap(), "40");
        write_server_text(&mut stream, "40{\"sid\":\"sock-bin\"}");

        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(
            String::from_utf8(payload).unwrap(),
            "451-[\"blob\",{\"nested\":{\"_placeholder\":true,\"num\":0}},\"tail\"]"
        );
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        assert_eq!(payload, vec![1, 2, 3]);

        write_server_text(
            &mut stream,
            "452-[\"asset\",{\"_placeholder\":true,\"num\":0},{\"_placeholder\":true,\"num\":1}]",
        );
        write_server_binary(&mut stream, &[9, 8, 7]);
        write_server_binary(&mut stream, &[42, 43]);
        write_server_text(
            &mut stream,
            "461-7[{\"_placeholder\":true,\"num\":0}]",
        );
        write_server_binary(&mut stream, &[5, 6]);

        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(String::from_utf8(payload).unwrap(), "41");
    });

    let mut client = SocketIoClient::connect(&SocketIoConnectOptions {
        url: format!("http://{addr}"),
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();
    let err = client
        .emit("bad", &[json!({"type": "Buffer", "data": [300]})])
        .unwrap_err();
    assert!(err.to_string().contains("Buffer"));

    client
        .emit(
            "blob",
            &[
                json!({"nested": {"type": "Buffer", "data": [1, 2, 3]}}),
                json!("tail"),
            ],
        )
        .unwrap();

    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Event { .. })) {
        SocketIoEvent::Event { name, args, ack_id } => {
            assert_eq!(name, "asset");
            assert_eq!(
                args,
                vec![
                    json!({"type": "Buffer", "data": [9, 8, 7]}),
                    json!({"type": "Buffer", "data": [42, 43]}),
                ]
            );
            assert_eq!(ack_id, None);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Ack { .. })) {
        SocketIoEvent::Ack { id, args } => {
            assert_eq!(id, 7);
            assert_eq!(args, vec![json!({"type": "Buffer", "data": [5, 6]})]);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    client.disconnect().unwrap();
    broker.join().unwrap();
}

#[test]
fn inbound_events_can_be_acknowledged_with_text_and_binary_args() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        handshake(&mut stream);
        write_server_text(&mut stream, "0{\"sid\":\"engine-ack\"}");
        let (_, payload) = read_client_frame(&mut stream);
        assert_eq!(String::from_utf8(payload).unwrap(), "40");
        write_server_text(&mut stream, "40{\"sid\":\"sock-ack\"}");

        write_server_text(&mut stream, "421[\"ask\",\"q\"]");
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(
            String::from_utf8(payload).unwrap(),
            "431[\"answer\",{\"ok\":true}]"
        );

        write_server_text(
            &mut stream,
            "451-2[\"binask\",{\"_placeholder\":true,\"num\":0}]",
        );
        write_server_binary(&mut stream, &[9, 8]);
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(
            String::from_utf8(payload).unwrap(),
            "461-2[\"binans\",{\"_placeholder\":true,\"num\":0}]"
        );
        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        assert_eq!(payload, vec![1, 2]);

        let (opcode, payload) = read_client_frame(&mut stream);
        assert_eq!(opcode, 0x1);
        assert_eq!(String::from_utf8(payload).unwrap(), "41");
    });

    let mut client = SocketIoClient::connect(&SocketIoConnectOptions {
        url: format!("http://{addr}"),
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();
    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Event { .. })) {
        SocketIoEvent::Event { name, args, ack_id } => {
            assert_eq!(name, "ask");
            assert_eq!(args, vec![json!("q")]);
            assert_eq!(ack_id, Some(1));
        }
        other => panic!("unexpected event: {other:?}"),
    }
    client
        .ack(1, &[json!("answer"), json!({"ok": true})])
        .unwrap();
    match poll_until(&mut client, |e| matches!(e, SocketIoEvent::Event { .. })) {
        SocketIoEvent::Event { name, args, ack_id } => {
            assert_eq!(name, "binask");
            assert_eq!(args, vec![json!({"type": "Buffer", "data": [9, 8]})]);
            assert_eq!(ack_id, Some(2));
        }
        other => panic!("unexpected event: {other:?}"),
    }
    client
        .ack(
            2,
            &[
                json!("binans"),
                json!({"type": "Buffer", "data": [1, 2]}),
            ],
        )
        .unwrap();
    client.disconnect().unwrap();
    broker.join().unwrap();
}
