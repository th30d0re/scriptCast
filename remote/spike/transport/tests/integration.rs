use futures_util::{SinkExt, StreamExt};
use spike_transport::{Config, app};
use std::{path::PathBuf, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

async fn server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let audio_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../ui/tests/fixtures/episode_small/Samples/Processed");
    tokio::spawn(async move {
        axum::serve(
            listener,
            app(Config {
                owner: "owner@example.test".into(),
                token: "secret".into(),
                audio_dir,
            }),
        )
        .await
        .unwrap();
    });
    port
}
async fn request(port: u16, path: &str, login: Option<&str>, extra: &str) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let auth = login
            .map(|s| format!("Tailscale-User-Login: {s}\r\n"))
            .unwrap_or_default();
        let message = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost\r\n{auth}{extra}Connection: close\r\n\r\n"
        );
        stream.write_all(message.as_bytes()).await.unwrap();
        let mut output = vec![];
        stream.read_to_end(&mut output).await.unwrap();
        output
    })
    .await
    .expect("HTTP response timed out")
}
#[tokio::test]
async fn missing_header_is_forbidden() {
    let response = request(server().await, "/v1/health", None, "").await;
    assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 403"));
}
#[tokio::test]
async fn wrong_login_is_forbidden() {
    let response = request(server().await, "/v1/health", Some("no@example.test"), "").await;
    assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 403"));
}
#[tokio::test]
async fn owner_health_including_encoded_login() {
    let port = server().await;
    for login in ["owner@example.test", "=?utf-8?q?owner=40example.test?="] {
        let response = request(port, "/v1/health", Some(login), "").await;
        assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 200"));
        let split = response.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
        let body: serde_json::Value = serde_json::from_slice(&response[split..]).unwrap();
        assert_eq!(
            body,
            serde_json::json!({"ok": true, "login": "owner@example.test"})
        );
    }
}
#[tokio::test]
async fn websocket_echo_and_ping() {
    tokio::time::timeout(Duration::from_secs(5), async {
        let port = server().await;
        let mut request = format!("ws://127.0.0.1:{port}/v1/ws")
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            "Tailscale-User-Login",
            "owner@example.test".parse().unwrap(),
        );
        let (mut ws, _) = connect_async(request).await.unwrap();
        ws.send(Message::Text("hello".into())).await.unwrap();
        assert_eq!(
            ws.next().await.unwrap().unwrap(),
            Message::Text("hello".into())
        );
        ws.send(Message::Ping(b"ping".to_vec().into()))
            .await
            .unwrap();
        assert_eq!(
            ws.next().await.unwrap().unwrap(),
            Message::Pong(b"ping".to_vec().into())
        );
        ws.close(None).await.unwrap();
    })
    .await
    .expect("WebSocket timed out");
}
#[tokio::test]
async fn audio_range_returns_100_wav_bytes() {
    let response = request(
        server().await,
        "/v1/audio/turn_1_0.wav?t=secret",
        Some("owner@example.test"),
        "Range: bytes=0-99\r\n",
    )
    .await;
    let split = response.windows(4).position(|x| x == b"\r\n\r\n").unwrap() + 4;
    let headers = String::from_utf8_lossy(&response[..split]);
    assert!(headers.starts_with("HTTP/1.1 206"));
    assert!(headers.contains("content-range: bytes 0-99/"));
    assert!(headers.contains("accept-ranges: bytes"));
    assert!(headers.contains("content-type: audio/wav"));
    assert_eq!(response.len() - split, 100);
    let fixture = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../ui/tests/fixtures/episode_small/Samples/Processed/turn_1_0.wav"),
    )
    .unwrap();
    assert_eq!(&response[split..], &fixture[..100]);
}
#[tokio::test]
async fn bad_audio_token_is_forbidden() {
    let response = request(
        server().await,
        "/v1/audio/turn_1_0.wav?t=no",
        Some("owner@example.test"),
        "",
    )
    .await;
    assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 403"));
}
#[tokio::test]
async fn traversal_is_rejected() {
    let response = request(
        server().await,
        "/v1/audio/%2E%2E?t=secret",
        Some("owner@example.test"),
        "",
    )
    .await;
    let text = String::from_utf8_lossy(&response);
    assert!(text.starts_with("HTTP/1.1 400") || text.starts_with("HTTP/1.1 404"));
}
