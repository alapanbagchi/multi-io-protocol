//! Tests for CDP payload serialization, target discovery, and live WebSocket behavior.

use std::time::Duration;

use futures_util::future::join_all;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;

use mio_bridge_cdp::{
    fetch_target_list, parse_target_list, CdpClient, CdpError, CdpMouseButton, CdpRequest,
    CdpResponse, DispatchKeyEventParams, DispatchMouseEventParams, InsertTextParams, KeyEventType,
    MouseEventType,
};

#[test]
fn input_enums_serialize_to_cdp_strings() {
    let mouse_events = [
        (MouseEventType::MousePressed, "mousePressed"),
        (MouseEventType::MouseReleased, "mouseReleased"),
        (MouseEventType::MouseMoved, "mouseMoved"),
        (MouseEventType::MouseWheel, "mouseWheel"),
    ];
    for (variant, expected) in mouse_events {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(expected));
    }

    let buttons = [
        (CdpMouseButton::None, "none"),
        (CdpMouseButton::Left, "left"),
        (CdpMouseButton::Middle, "middle"),
        (CdpMouseButton::Right, "right"),
        (CdpMouseButton::Back, "back"),
        (CdpMouseButton::Forward, "forward"),
    ];
    for (variant, expected) in buttons {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(expected));
    }

    let key_events = [
        (KeyEventType::KeyDown, "keyDown"),
        (KeyEventType::KeyUp, "keyUp"),
        (KeyEventType::RawKeyDown, "rawKeyDown"),
        (KeyEventType::Char, "char"),
    ];
    for (variant, expected) in key_events {
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(expected));
    }
}

#[test]
fn dispatch_mouse_event_payload_serializes_camel_case() {
    let params = DispatchMouseEventParams {
        event_type: MouseEventType::MousePressed,
        x: 120.5,
        y: 240.25,
        modifiers: Some(2),
        button: Some(CdpMouseButton::Left),
        click_count: Some(1),
        delta_x: None,
        delta_y: None,
    };
    let request = CdpRequest::new(7, "Input.dispatchMouseEvent", params);
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({
            "id": 7,
            "method": "Input.dispatchMouseEvent",
            "params": {
                "type": "mousePressed",
                "x": 120.5,
                "y": 240.25,
                "modifiers": 2,
                "button": "left",
                "clickCount": 1
            }
        })
    );

    let wheel = DispatchMouseEventParams::new(MouseEventType::MouseWheel, 0.0, 0.0);
    let wheel = DispatchMouseEventParams {
        delta_x: Some(-10.0),
        delta_y: Some(120.0),
        ..wheel
    };
    assert_eq!(
        serde_json::to_value(&wheel).unwrap(),
        json!({
            "type": "mouseWheel",
            "x": 0.0,
            "y": 0.0,
            "deltaX": -10.0,
            "deltaY": 120.0
        })
    );
}

#[test]
fn dispatch_key_event_payload_serializes_camel_case() {
    let params = DispatchKeyEventParams {
        event_type: KeyEventType::KeyDown,
        modifiers: Some(8),
        text: Some("a".into()),
        unmodified_text: Some("a".into()),
        key: Some("a".into()),
        code: Some("KeyA".into()),
        windows_virtual_key_code: Some(65),
        native_virtual_key_code: Some(65),
    };
    let request = CdpRequest::new(8, "Input.dispatchKeyEvent", params);
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({
            "id": 8,
            "method": "Input.dispatchKeyEvent",
            "params": {
                "type": "keyDown",
                "modifiers": 8,
                "text": "a",
                "unmodifiedText": "a",
                "key": "a",
                "code": "KeyA",
                "windowsVirtualKeyCode": 65,
                "nativeVirtualKeyCode": 65
            }
        })
    );

    let minimal = DispatchKeyEventParams::new(KeyEventType::KeyUp);
    assert_eq!(
        serde_json::to_value(&minimal).unwrap(),
        json!({ "type": "keyUp" })
    );
}

#[test]
fn insert_text_payload_serializes() {
    let request = CdpRequest::new(9, "Input.insertText", InsertTextParams::new("hello"));
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({
            "id": 9,
            "method": "Input.insertText",
            "params": { "text": "hello" }
        })
    );
}

#[test]
fn cdp_response_deserializes_success_error_and_events() {
    let success: CdpResponse =
        serde_json::from_str(r#"{"id":3,"result":{"frameId":"1"}}"#).unwrap();
    assert_eq!(success.id, Some(3));
    assert_eq!(success.result, Some(json!({ "frameId": "1" })));
    assert!(success.error.is_none());

    let failure: CdpResponse =
        serde_json::from_str(r#"{"id":4,"error":{"code":-32601,"message":"Method not found"}}"#)
            .unwrap();
    assert_eq!(failure.id, Some(4));
    assert!(failure.result.is_none());
    let remote = failure.error.unwrap();
    assert_eq!(remote.code, -32601);
    assert_eq!(remote.message, "Method not found");

    let event: CdpResponse =
        serde_json::from_str(r#"{"method":"Runtime.executionContextCreated"}"#).unwrap();
    assert_eq!(event.id, None);
    assert!(event.result.is_none());
    assert!(event.error.is_none());
}

#[test]
fn parse_target_list_handles_present_and_missing_debugger_urls() {
    let sample = r#"[
        {
            "id": "ABC",
            "type": "page",
            "title": "Example",
            "url": "https://example.test/",
            "webSocketDebuggerUrl": "ws://127.0.0.1:9222/devtools/page/ABC"
        },
        {
            "id": "DEF",
            "type": "service_worker",
            "title": "Worker",
            "url": "https://example.test/sw.js"
        }
    ]"#;
    let targets = parse_target_list(sample).unwrap();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].id, "ABC");
    assert_eq!(targets[0].target_type, "page");
    assert_eq!(targets[0].title, "Example");
    assert_eq!(targets[0].url, "https://example.test/");
    assert_eq!(
        targets[0].web_socket_debugger_url.as_deref(),
        Some("ws://127.0.0.1:9222/devtools/page/ABC")
    );
    assert_eq!(targets[1].id, "DEF");
    assert_eq!(targets[1].target_type, "service_worker");
    assert_eq!(targets[1].web_socket_debugger_url, None);
}

#[test]
fn parse_target_list_rejects_invalid_json() {
    assert!(matches!(
        parse_target_list("not-json"),
        Err(CdpError::Serialization(_))
    ));
    assert!(matches!(
        parse_target_list(r#"{"id":"not-an-array"}"#),
        Err(CdpError::Serialization(_))
    ));
}

async fn spawn_http_server(response: Vec<u8>) -> (u16, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 512];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = socket.read(&mut chunk).await.unwrap();
            if read == 0 {
                break;
            }
            request.extend_from_slice(&chunk[..read]);
        }
        socket.write_all(&response).await.unwrap();
        socket.flush().await.unwrap();
        socket.shutdown().await.unwrap();
        String::from_utf8_lossy(&request).into_owned()
    });
    (port, handle)
}

const TARGETS_JSON: &str = r#"[{"id":"1","type":"page","title":"T","url":"http://example.test/","webSocketDebuggerUrl":"ws://127.0.0.1:9222/devtools/page/1"}]"#;

#[tokio::test]
async fn fetch_target_list_decodes_content_length_response() {
    let body = TARGETS_JSON;
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
        body.len(),
        body
    )
    .into_bytes();
    let (port, server) = spawn_http_server(response).await;

    let targets = timeout(Duration::from_secs(2), fetch_target_list(port))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].id, "1");
    assert_eq!(
        targets[0].web_socket_debugger_url.as_deref(),
        Some("ws://127.0.0.1:9222/devtools/page/1")
    );

    let request = server.await.unwrap();
    assert!(request.starts_with("GET /json/list HTTP/1.1"));
}

#[tokio::test]
async fn fetch_target_list_reads_until_eof_without_content_length() {
    let response =
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{TARGETS_JSON}")
            .into_bytes();
    let (port, server) = spawn_http_server(response).await;

    let targets = timeout(Duration::from_secs(2), fetch_target_list(port))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].target_type, "page");
    let _ = server.await.unwrap();
}

async fn spawn_echo_server() -> (String, JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        let mut received = Vec::new();
        while let Some(item) = ws.next().await {
            let message = match item {
                Ok(message) => message,
                Err(_) => break,
            };
            match message {
                Message::Text(text) => {
                    let request: Value = serde_json::from_str(text.as_str()).unwrap();
                    let id = request["id"].as_u64().unwrap();
                    let method = request["method"].as_str().unwrap().to_owned();
                    let is_boom = request
                        .get("params")
                        .and_then(|params| params.get("text"))
                        .and_then(Value::as_str)
                        == Some("boom");
                    received.push(request);
                    let response = if is_boom {
                        json!({
                            "id": id,
                            "error": { "code": -32602, "message": "Invalid parameters" }
                        })
                    } else {
                        json!({ "id": id, "result": { "method": method } })
                    };
                    ws.send(Message::Text(response.to_string().into()))
                        .await
                        .unwrap();
                }
                Message::Close(_) => {
                    let _ = ws.close(None).await;
                    break;
                }
                _ => {}
            }
        }
        received
    });
    (format!("ws://{address}"), handle)
}

#[tokio::test]
async fn dispatch_input_commands_round_trip_and_clean_close() {
    let (url, server) = spawn_echo_server().await;
    let client = CdpClient::connect(&url).await.unwrap();

    let mut mouse = DispatchMouseEventParams::new(MouseEventType::MouseMoved, 10.0, 20.0);
    mouse.modifiers = Some(0);
    mouse.button = Some(CdpMouseButton::None);
    client.dispatch_mouse_event(mouse).await.unwrap();

    let mut key = DispatchKeyEventParams::new(KeyEventType::KeyDown);
    key.key = Some("Enter".into());
    key.code = Some("Enter".into());
    key.windows_virtual_key_code = Some(13);
    client.dispatch_key_event(key).await.unwrap();

    client.insert_text("hello").await.unwrap();
    let ping = client
        .send_raw("Custom.ping", json!({ "value": 42 }))
        .await
        .unwrap();
    assert_eq!(ping, json!({ "method": "Custom.ping" }));

    client.close().await.unwrap();
    assert!(client.is_closed());
    assert!(matches!(
        client.send_raw("Custom.afterClose", json!({})).await,
        Err(CdpError::Closed)
    ));

    let received = timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
    let methods: Vec<&str> = received
        .iter()
        .map(|request| request["method"].as_str().unwrap())
        .collect();
    assert_eq!(
        methods,
        vec![
            "Input.dispatchMouseEvent",
            "Input.dispatchKeyEvent",
            "Input.insertText",
            "Custom.ping"
        ]
    );
    assert_eq!(received[0]["params"]["type"], "mouseMoved");
    assert_eq!(received[0]["params"]["x"], 10.0);
    assert_eq!(received[0]["params"]["y"], 20.0);
    assert_eq!(received[1]["params"]["type"], "keyDown");
    assert_eq!(received[1]["params"]["code"], "Enter");
    assert_eq!(received[2]["params"]["text"], "hello");
    assert_eq!(received[3]["params"]["value"], 42);
}

#[tokio::test]
async fn remote_cdp_error_is_surfaced() {
    let (url, server) = spawn_echo_server().await;
    let client = CdpClient::connect(&url).await.unwrap();

    match client.insert_text("boom").await.unwrap_err() {
        CdpError::RemoteError { code, message } => {
            assert_eq!(code, -32602);
            assert_eq!(message, "Invalid parameters");
        }
        other => panic!("expected remote error, got {other:?}"),
    }

    client.close().await.unwrap();
    timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn concurrent_requests_are_routed_by_id() {
    let count = 8usize;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        let mut requests = Vec::new();
        while requests.len() < count {
            let message = ws.next().await.unwrap().unwrap();
            if let Message::Text(text) = message {
                requests.push(serde_json::from_str::<Value>(text.as_str()).unwrap());
            }
        }

        let mut ids: Vec<u64> = requests
            .iter()
            .map(|request| request["id"].as_u64().unwrap())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, (1..=count as u64).collect::<Vec<_>>());

        for request in requests.iter().rev() {
            let id = request["id"].as_u64().unwrap();
            let response = json!({
                "id": id,
                "result": { "marker": request["params"]["marker"] }
            });
            ws.send(Message::Text(response.to_string().into()))
                .await
                .unwrap();
        }

        while let Some(Ok(message)) = ws.next().await {
            if matches!(message, Message::Close(_)) {
                let _ = ws.close(None).await;
                break;
            }
        }
    });

    let client = CdpClient::connect(&format!("ws://{address}"))
        .await
        .unwrap();
    let requests = (0..count).map(|marker| {
        let client = &client;
        async move {
            let result = client
                .send_raw("Test.ping", json!({ "marker": marker }))
                .await
                .unwrap();
            assert_eq!(result["marker"].as_u64().unwrap(), marker as u64);
        }
    });
    join_all(requests).await;

    client.close().await.unwrap();
    timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn command_timeout_is_enforced() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = accept_async(stream).await.unwrap();
        while let Some(Ok(message)) = ws.next().await {
            if matches!(message, Message::Close(_)) {
                let _ = ws.close(None).await;
                break;
            }
        }
    });

    let client = CdpClient::connect(&format!("ws://{address}"))
        .await
        .unwrap()
        .with_timeout(Duration::from_millis(100));
    assert_eq!(client.timeout(), Duration::from_millis(100));
    assert!(matches!(
        client.insert_text("slow").await,
        Err(CdpError::Timeout)
    ));

    client.close().await.unwrap();
    timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn connect_rejects_non_websocket_url() {
    assert!(matches!(
        CdpClient::connect("http://127.0.0.1:9222").await,
        Err(CdpError::InvalidUrl(_))
    ));
}

#[tokio::test]
async fn fetch_target_list_rejects_oversized_http_body() {
    let oversized_len = 4 * 1024 * 1024 + 1;
    let header_response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {oversized_len}\r\n\r\n[]"
    )
    .into_bytes();
    let (port, server) = spawn_http_server(header_response).await;
    match fetch_target_list(port).await {
        Err(CdpError::Protocol(msg)) => assert!(msg.contains("HTTP body too large"), "{msg}"),
        other => panic!("expected HTTP body too large error, got {other:?}"),
    }
    let _ = server.await;

    let mut streamed = b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n".to_vec();
    streamed.resize(streamed.len() + oversized_len, b' ');
    let (port, server) = spawn_http_server(streamed).await;
    match fetch_target_list(port).await {
        Err(CdpError::Protocol(msg)) => assert!(msg.contains("HTTP body too large"), "{msg}"),
        other => panic!("expected HTTP body too large error, got {other:?}"),
    }
    let _ = server.await;
}
