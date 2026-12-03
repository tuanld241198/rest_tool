//! Client WebSocket tự viết, kiểm tra với server tungstenite trong `testkit`.

use std::time::Duration;

use rest_tool_core::ws::{WebSocket, WsMessage};
use rest_tool_core::{Error, Header, HttpClient};

async fn connect(url: &str, headers: &[Header]) -> WebSocket {
    HttpClient::new()
        .unwrap()
        .websocket(url, headers, Some(Duration::from_secs(5)))
        .await
        .expect("kết nối websocket")
}

#[tokio::test]
async fn handshake_sends_headers_and_echoes_text_and_binary() {
    let server = testkit::ws_server();
    let mut ws = connect(
        &server.url("/chat?x=1"),
        &[
            Header::new("X-Test", "có dấu? không, ascii"),
            // Header handshake do client tự đặt: header trùng tên của người dùng bị bỏ.
            Header::new("Upgrade", "h2c"),
        ],
    )
    .await;
    let headers = server.last_headers.lock().unwrap().clone();
    let get = |n: &str| {
        headers
            .iter()
            .filter(|(k, _)| k == n)
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(get("x-test"), ["có dấu? không, ascii"]);
    assert_eq!(get("upgrade"), ["websocket"]);
    assert_eq!(get("sec-websocket-version"), ["13"]);

    ws.send_text("xin chào").await.unwrap();
    assert_eq!(ws.recv().await.unwrap(), WsMessage::Text("xin chào".into()));
    ws.send_binary(&[0, 1, 2, 255]).await.unwrap();
    assert_eq!(
        ws.recv().await.unwrap(),
        WsMessage::Binary(vec![0, 1, 2, 255])
    );
}

#[tokio::test]
async fn large_messages_use_extended_lengths() {
    let server = testkit::ws_server();
    let mut ws = connect(&server.url("/"), &[]).await;
    for len in [125usize, 126, 65_535, 65_536, 300_000] {
        let text = "a".repeat(len);
        ws.send_text(&text).await.unwrap();
        assert_eq!(ws.recv().await.unwrap(), WsMessage::Text(text));
    }
}

#[tokio::test]
async fn fragmented_message_is_reassembled() {
    let server = testkit::ws_server();
    let mut ws = connect(&server.url("/"), &[]).await;
    ws.send_text("fragment").await.unwrap();
    assert_eq!(
        ws.recv().await.unwrap(),
        WsMessage::Text("hello world".into())
    );
}

#[tokio::test]
async fn server_ping_is_returned_and_pong_reaches_server() {
    let server = testkit::ws_server();
    let mut ws = connect(&server.url("/"), &[]).await;
    ws.send_text("ping").await.unwrap();
    let WsMessage::Ping(p) = ws.recv().await.unwrap() else {
        panic!("phải nhận Ping");
    };
    assert_eq!(p, b"p");
    ws.send_pong(&p).await.unwrap();
    assert_eq!(ws.recv().await.unwrap(), WsMessage::Text("pong:p".into()));
}

#[tokio::test]
async fn server_close_is_reported_with_code_and_reason() {
    let server = testkit::ws_server();
    let mut ws = connect(&server.url("/"), &[]).await;
    ws.send_text("close").await.unwrap();
    assert_eq!(
        ws.recv().await.unwrap(),
        WsMessage::Close(Some((1000, "bye".into())))
    );
    ws.close(1000, "").await.unwrap();
    // Server đóng TCP sau khi nhận Close trả lời.
    assert!(ws.recv().await.is_err());
}

#[tokio::test]
async fn non_websocket_endpoint_is_a_clear_error() {
    let server = testkit::http_server();
    let err = HttpClient::new()
        .unwrap()
        .websocket(&server.url("/hello"), &[], Some(Duration::from_secs(5)))
        .await
        .unwrap_err();
    let Error::WebSocket(msg) = err else {
        panic!("{err:?}")
    };
    assert!(msg.contains("HTTP 200"), "{msg}");
}

#[tokio::test]
async fn refused_connection_is_connect_error() {
    let err = HttpClient::new()
        .unwrap()
        .websocket("ws://127.0.0.1:1/", &[], Some(Duration::from_secs(5)))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Connect(_)), "{err:?}");
}
