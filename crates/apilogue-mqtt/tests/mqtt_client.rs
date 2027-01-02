use apilogue_mqtt::{MqttClient, MqttConnectOptions, MqttError, MqttEvent};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

fn encode_remaining_length(mut len: usize, out: &mut Vec<u8>) {
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
}

fn write_packet(stream: &mut TcpStream, header: u8, body: &[u8]) {
    let mut out = vec![header];
    encode_remaining_length(body.len(), &mut out);
    out.extend_from_slice(body);
    stream.write_all(&out).unwrap();
    stream.flush().unwrap();
}

fn read_packet(stream: &mut TcpStream) -> (u8, Vec<u8>) {
    let mut h = [0u8; 1];
    stream.read_exact(&mut h).unwrap();
    let mut multiplier = 1usize;
    let mut value = 0usize;
    loop {
        let mut b = [0u8; 1];
        stream.read_exact(&mut b).unwrap();
        value += ((b[0] & 0x7f) as usize) * multiplier;
        if b[0] & 0x80 == 0 {
            break;
        }
        multiplier *= 128;
    }
    let mut body = vec![0u8; value];
    stream.read_exact(&mut body).unwrap();
    (h[0], body)
}

fn read_string(body: &[u8], pos: &mut usize) -> String {
    let len = u16::from_be_bytes([body[*pos], body[*pos + 1]]) as usize;
    *pos += 2;
    let text = String::from_utf8(body[*pos..*pos + len].to_vec()).unwrap();
    *pos += len;
    text
}

fn encode_string(text: &str, out: &mut Vec<u8>) {
    out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
}

fn poll_until<F>(client: &mut MqttClient, mut predicate: F) -> MqttEvent
where
    F: FnMut(&MqttEvent) -> bool,
{
    for _ in 0..50 {
        if let Some(event) = client.poll().unwrap() {
            if predicate(&event) {
                return event;
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
    panic!("expected MQTT event not received");
}

#[test]
fn connect_subscribe_publish_and_receive_roundtrip() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();

        let (header, body) = read_packet(&mut stream);
        assert_eq!(header, 0x10);
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "MQTT");
        assert_eq!(body[pos], 4);
        pos += 1;
        let flags = body[pos];
        pos += 1;
        assert_eq!(flags & 0x02, 0x02, "clean session");
        assert_eq!(flags & 0x80, 0x80, "username flag");
        assert_eq!(flags & 0x40, 0x40, "password flag");
        let keep_alive = u16::from_be_bytes([body[pos], body[pos + 1]]);
        pos += 2;
        assert_eq!(keep_alive, 30);
        assert_eq!(read_string(&body, &mut pos), "tester");
        assert_eq!(read_string(&body, &mut pos), "alice");
        assert_eq!(read_string(&body, &mut pos), "s3cret");
        write_packet(&mut stream, 0x20, &[0x00, 0x00]);

        let (header, body) = read_packet(&mut stream);
        assert_eq!(header, 0x82, "SUBSCRIBE with reserved flags 0010");
        let packet_id = u16::from_be_bytes([body[0], body[1]]);
        let mut pos = 2usize;
        assert_eq!(read_string(&body, &mut pos), "demo/topic");
        assert_eq!(body[pos], 1);
        write_packet(
            &mut stream,
            0x90,
            &[0x00, packet_id as u8, 0x01],
        );
        // The packet id is allocated from 1, so the SUBACK id is 1.
        assert_eq!(body[0], 0);

        // Send QoS 1 PUBLISH to the client and expect PUBACK.
        let mut body = Vec::new();
        encode_string("demo/topic", &mut body);
        body.extend_from_slice(&[0x00, 0x07]);
        body.extend_from_slice(br#"{"ok":true}"#);
        write_packet(&mut stream, 0x32, &body);
        let (header, body) = read_packet(&mut stream);
        assert_eq!(header, 0x40, "PUBACK");
        assert_eq!(body, vec![0x00, 0x07]);

        // Receive client PUBLISH QoS 1 and acknowledge it.
        let (header, body) = read_packet(&mut stream);
        assert_eq!(header & 0xf0, 0x30);
        assert_eq!((header >> 1) & 0x03, 1);
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "out/topic");
        let publish_id = u16::from_be_bytes([body[pos], body[pos + 1]]);
        pos += 2;
        assert_eq!(&body[pos..], b"hi");
        write_packet(
            &mut stream,
            0x40,
            &[(publish_id >> 8) as u8, publish_id as u8],
        );

        let (header, _) = read_packet(&mut stream);
        assert_eq!(header, 0xC0, "PINGREQ");
        write_packet(&mut stream, 0xD0, &[]);
        let (header, _) = read_packet(&mut stream);
        assert_eq!(header, 0xE0, "DISCONNECT");
    });

    let mut client = MqttClient::connect(&MqttConnectOptions {
        url: format!("mqtt://{addr}"),
        client_id: "tester".into(),
        username: "alice".into(),
        password: "s3cret".into(),
        keep_alive_secs: 30,
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();

    let sub_id = client
        .subscribe(&[("demo/topic".to_string(), 1)])
        .unwrap();
    assert_eq!(sub_id, 1);
    match poll_until(&mut client, |e| matches!(e, MqttEvent::SubAck { .. })) {
        MqttEvent::SubAck {
            packet_id,
            granted,
        } => {
            assert_eq!(packet_id, 1);
            assert_eq!(granted, vec![1]);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    match poll_until(&mut client, |e| matches!(e, MqttEvent::Message(_))) {
        MqttEvent::Message(msg) => {
            assert_eq!(msg.topic, "demo/topic");
            assert_eq!(msg.payload, br#"{"ok":true}"#);
            assert_eq!(msg.qos, 1);
            assert!(!msg.retain);
            assert_eq!(msg.packet_id, Some(7));
            assert_eq!(msg.payload_text(), r#"{"ok":true}"#);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    let pub_ack_id = client
        .publish("out/topic", b"hi", 1, false)
        .unwrap()
        .unwrap();
    assert_eq!(pub_ack_id, 2);
    match poll_until(&mut client, |e| matches!(e, MqttEvent::PubAck { .. })) {
        MqttEvent::PubAck { packet_id } => assert_eq!(packet_id, 2),
        other => panic!("unexpected event: {other:?}"),
    }

    client.ping().unwrap();
    match poll_until(&mut client, |e| matches!(e, MqttEvent::PingResp)) {
        MqttEvent::PingResp => {}
        other => panic!("unexpected event: {other:?}"),
    }

    client.disconnect().unwrap();
    broker.join().unwrap();
}

#[test]
fn connack_error_maps_to_chinese_message() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_packet(&mut stream);
        write_packet(&mut stream, 0x20, &[0x00, 0x04]);
    });

    let err = match MqttClient::connect(&MqttConnectOptions {
        url: format!("mqtt://{addr}"),
        client_id: "tester".into(),
        read_timeout_ms: 100,
        ..Default::default()
    }) {
        Ok(_) => panic!("connect should fail on CONNACK code 4"),
        Err(err) => err,
    };
    match &err {
        MqttError::ConnAck { code, reason } => {
            assert_eq!(*code, 4);
            assert_eq!(reason, "用户名或密码错误");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    assert!(err.to_string().contains("用户名或密码错误"));
    broker.join().unwrap();
}

#[test]
fn publish_qos2_completes_handshake_and_invalid_requests_are_rejected() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let (header, _) = read_packet(&mut stream);
        assert_eq!(header, 0x10);
        write_packet(&mut stream, 0x20, &[0x00, 0x00]);

        let (header, body) = read_packet(&mut stream);
        assert_eq!(header & 0xf0, 0x30);
        assert_eq!((header >> 1) & 0x03, 2, "PUBLISH QoS 2");
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "qos2/topic");
        let packet_id = u16::from_be_bytes([body[pos], body[pos + 1]]);
        pos += 2;
        assert_eq!(&body[pos..], b"payload");
        write_packet(
            &mut stream,
            0x50,
            &[(packet_id >> 8) as u8, packet_id as u8],
        );

        let (header, body) = read_packet(&mut stream);
        assert_eq!(header, 0x62, "PUBREL fixed header flags must be 0010");
        assert_eq!(body, vec![(packet_id >> 8) as u8, packet_id as u8]);
        write_packet(
            &mut stream,
            0x70,
            &[(packet_id >> 8) as u8, packet_id as u8],
        );
    });
    let mut client = MqttClient::connect(&MqttConnectOptions {
        url: format!("mqtt://{addr}"),
        client_id: "tester".into(),
        read_timeout_ms: 50,
        ..Default::default()
    })
    .unwrap();
    let packet_id = client
        .publish("qos2/topic", b"payload", 2, false)
        .unwrap()
        .expect("QoS 2 publish id");
    assert_eq!(packet_id, 1);
    match poll_until(&mut client, |e| matches!(e, MqttEvent::PubRec { .. })) {
        MqttEvent::PubRec { packet_id } => assert_eq!(packet_id, 1),
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| matches!(e, MqttEvent::PubComp { .. })) {
        MqttEvent::PubComp { packet_id } => assert_eq!(packet_id, 1),
        other => panic!("unexpected event: {other:?}"),
    }
    let err = client.publish("a", b"x", 3, false).unwrap_err();
    assert!(err.to_string().contains("QoS"));
    assert!(client.subscribe(&[]).is_err());
    assert!(client.unsubscribe("  ").is_err());
    broker.join().unwrap();
}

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

fn ws_handshake(stream: &mut TcpStream) -> String {
    let request = read_http_upgrade(stream);
    assert!(request.starts_with("GET /mqtt HTTP/1.1"), "{request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("sec-websocket-protocol: mqtt"),
        "{request}"
    );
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
        .expect("missing Sec-WebSocket-Key");
    let accept = apilogue_websocket::accept_key(&key);
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: mqtt\r\n\r\n"
    );
    stream.write_all(response.as_bytes()).unwrap();
    stream.flush().unwrap();
    request
}

fn read_ws_frame(stream: &mut TcpStream) -> (u8, Vec<u8>) {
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
        for (idx, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[idx % 4];
        }
    }
    (opcode, payload)
}

fn write_ws_binary(stream: &mut TcpStream, payload: &[u8]) {
    let mut frame = vec![0x82u8];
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

fn parse_mqtt_packet(bytes: &[u8]) -> (u8, Vec<u8>) {
    let header = bytes[0];
    let mut idx = 1usize;
    let mut multiplier = 1usize;
    let mut value = 0usize;
    loop {
        let byte = bytes[idx];
        idx += 1;
        value += ((byte & 0x7f) as usize) * multiplier;
        if byte & 0x80 == 0 {
            break;
        }
        multiplier *= 128;
    }
    (header, bytes[idx..idx + value].to_vec())
}

fn mqtt_packet_bytes(header: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![header];
    encode_remaining_length(body.len(), &mut out);
    out.extend_from_slice(body);
    out
}

#[test]
fn mqtt_over_websocket_connects_subscribes_publishes_and_receives() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        ws_handshake(&mut stream);

        let (opcode, payload) = read_ws_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        let (header, body) = parse_mqtt_packet(&payload);
        assert_eq!(header, 0x10);
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "MQTT");
        assert_eq!(body[pos], 4);
        pos += 1;
        let flags = body[pos];
        pos += 1;
        assert_eq!(flags & 0x02, 0x02);
        pos += 2; // keep alive
        assert_eq!(read_string(&body, &mut pos), "ws-client");
        write_ws_binary(&mut stream, &mqtt_packet_bytes(0x20, &[0x00, 0x00]));

        let (opcode, payload) = read_ws_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        let (header, body) = parse_mqtt_packet(&payload);
        assert_eq!(header, 0x82);
        let packet_id = u16::from_be_bytes([body[0], body[1]]);
        let mut pos = 2usize;
        assert_eq!(read_string(&body, &mut pos), "demo/topic");
        assert_eq!(body[pos], 1);
        write_ws_binary(
            &mut stream,
            &mqtt_packet_bytes(0x90, &[0x00, packet_id as u8, 0x01]),
        );

        let mut publish = Vec::new();
        encode_string("demo/topic", &mut publish);
        publish.extend_from_slice(&[0x00, 0x07]);
        publish.extend_from_slice(br#"{"ok":true}"#);
        write_ws_binary(&mut stream, &mqtt_packet_bytes(0x32, &publish));

        let (opcode, payload) = read_ws_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        let (header, body) = parse_mqtt_packet(&payload);
        assert_eq!(header, 0x40);
        assert_eq!(body, vec![0x00, 0x07]);

        let (opcode, payload) = read_ws_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        let (header, body) = parse_mqtt_packet(&payload);
        assert_eq!(header & 0xf0, 0x30);
        assert_eq!((header >> 1) & 0x03, 1);
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "out/topic");
        let publish_id = u16::from_be_bytes([body[pos], body[pos + 1]]);
        pos += 2;
        assert_eq!(&body[pos..], b"hi");
        write_ws_binary(
            &mut stream,
            &mqtt_packet_bytes(0x40, &[(publish_id >> 8) as u8, publish_id as u8]),
        );

        let (opcode, payload) = read_ws_frame(&mut stream);
        assert_eq!(opcode, 0x2);
        let (header, _) = parse_mqtt_packet(&payload);
        assert_eq!(header, 0xE0, "DISCONNECT");
    });

    let mut client = MqttClient::connect(&MqttConnectOptions {
        url: format!("ws://{addr}/mqtt"),
        client_id: "ws-client".into(),
        keep_alive_secs: 30,
        read_timeout_ms: 100,
        ..Default::default()
    })
    .unwrap();
    let sub_id = client
        .subscribe(&[("demo/topic".to_string(), 1)])
        .unwrap();
    assert_eq!(sub_id, 1);
    match poll_until(&mut client, |e| matches!(e, MqttEvent::SubAck { .. })) {
        MqttEvent::SubAck {
            packet_id,
            granted,
        } => {
            assert_eq!(packet_id, 1);
            assert_eq!(granted, vec![1]);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    match poll_until(&mut client, |e| matches!(e, MqttEvent::Message(_))) {
        MqttEvent::Message(msg) => {
            assert_eq!(msg.topic, "demo/topic");
            assert_eq!(msg.payload, br#"{"ok":true}"#);
            assert_eq!(msg.qos, 1);
        }
        other => panic!("unexpected event: {other:?}"),
    }
    let pub_id = client
        .publish("out/topic", b"hi", 1, false)
        .unwrap()
        .unwrap();
    assert_eq!(pub_id, 2);
    match poll_until(&mut client, |e| matches!(e, MqttEvent::PubAck { .. })) {
        MqttEvent::PubAck { packet_id } => assert_eq!(packet_id, 2),
        other => panic!("unexpected event: {other:?}"),
    }
    client.disconnect().unwrap();
    broker.join().unwrap();
}

#[test]
fn mqtt_tcp_connects_through_http_connect_proxy() {
    let proxy_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy_addr = proxy_listener.local_addr().unwrap();
    let proxy = thread::spawn(move || {
        let (mut stream, _) = proxy_listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
            if request.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let request = String::from_utf8(request).unwrap();
        assert!(
            request.starts_with("CONNECT 127.0.0.1:1883 HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request.contains("Proxy-Authorization: Basic YWxpY2U6czNjcmV0\r\n"),
            "{request}"
        );
        stream
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .unwrap();
        stream.flush().unwrap();

        let (header, body) = read_packet(&mut stream);
        assert_eq!(header, 0x10);
        let mut pos = 0usize;
        assert_eq!(read_string(&body, &mut pos), "MQTT");
        assert_eq!(body[pos], 4);
        pos += 1;
        pos += 1; // flags
        pos += 2; // keep alive
        assert_eq!(read_string(&body, &mut pos), "proxy-client");
        write_packet(&mut stream, 0x20, &[0x00, 0x00]);
        let (header, _) = read_packet(&mut stream);
        assert_eq!(header, 0xE0, "DISCONNECT");
    });

    let mut client = MqttClient::connect(&MqttConnectOptions {
        url: "mqtt://127.0.0.1:1883".into(),
        client_id: "proxy-client".into(),
        read_timeout_ms: 100,
        proxy: Some(format!("http://alice:s3cret@{proxy_addr}")),
        ..Default::default()
    })
    .unwrap();
    client.disconnect().unwrap();
    proxy.join().unwrap();
}
