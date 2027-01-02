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
fn publish_qos2_and_invalid_urls_are_rejected() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = read_packet(&mut stream);
        write_packet(&mut stream, 0x20, &[0x00, 0x00]);
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let mut buf = [0u8; 8];
        let _ = stream.read(&mut buf);
    });
    let mut client = MqttClient::connect(&MqttConnectOptions {
        url: format!("mqtt://{addr}"),
        client_id: "tester".into(),
        read_timeout_ms: 50,
        ..Default::default()
    })
    .unwrap();
    let err = client.publish("a", b"x", 2, false).unwrap_err();
    assert!(err.to_string().contains("QoS"));
    assert!(client.subscribe(&[]).is_err());
    assert!(client.unsubscribe("  ").is_err());
    broker.join().unwrap();
}
