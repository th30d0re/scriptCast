use futures_util::{SinkExt, StreamExt};
use scriptcast_remote::{AppState, config::Config, http, protocol::Envelope};
use std::path::PathBuf;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

const OWNER: &str = "owner@example.com";

#[tokio::test]
async fn phase_a_wire_and_http_contract() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    let config = Config {
        port: 0,
        owner_login: OWNER.into(),
        project_roots: vec![fixtures.to_string_lossy().into_owned()],
        ring_events: 5000,
        lan: false,
        lan_port: None,
    };
    let state = AppState::new(config).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(http::serve(listener, state));
    let ws_url = format!("ws://{address}/v1/ws");

    assert_rejected(&ws_url, None).await;
    assert_rejected(&ws_url, Some("different@example.com")).await;

    let mut incompatible = connect(&ws_url).await;
    send(
        &mut incompatible,
        serde_json::json!({
            "type": "hello", "id": 1,
            "body": {"protocol": 2, "app_version": "test", "device": "test"}
        }),
    )
    .await;
    let reply = receive(&mut incompatible).await;
    assert_eq!(reply.kind, "incompatible");
    assert_eq!(reply.id, Some(1));
    assert_eq!(reply.body, serde_json::json!({"min": 1, "max": 1}));

    let mut socket = connect(&ws_url).await;
    send(
        &mut socket,
        serde_json::json!({
            "type": "hello", "id": 10,
            "body": {"protocol": 1, "app_version": "test", "device": "test"}
        }),
    )
    .await;
    let welcome = receive(&mut socket).await;
    assert_eq!(welcome.kind, "welcome");
    let token = welcome.body["audio_token"].as_str().unwrap().to_owned();

    send(
        &mut socket,
        serde_json::json!({"type":"list_episodes","id":11,"body":{}}),
    )
    .await;
    let episodes = receive(&mut socket).await;
    assert_eq!(episodes.kind, "episodes");
    let fixture = episodes.body["episodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|episode| episode["title"] == "episode_small")
        .expect("fixture episode returned");
    let episode_id = fixture["episode_id"].as_str().unwrap().to_owned();

    send(
        &mut socket,
        serde_json::json!({
            "type":"open_episode","id":12,"body":{"episode_id":episode_id}
        }),
    )
    .await;
    let episode = receive(&mut socket).await;
    assert_eq!(episode.kind, "episode");
    assert_eq!(episode.body["title"], "episode_small");

    send(
        &mut socket,
        serde_json::json!({
            "type":"turns","id":13,"body":{"episode_id":episode_id,"offset":0}
        }),
    )
    .await;
    let turns = receive(&mut socket).await;
    assert_eq!(turns.kind, "turn_page");
    assert!(
        turns.body["turns"]
            .as_array()
            .unwrap()
            .iter()
            .any(|turn| turn["index"] == 1)
    );

    for invalid in ["../../etc", "%2E%2E"] {
        send(
            &mut socket,
            serde_json::json!({
                "type":"open_episode","id":14,"body":{"episode_id":invalid}
            }),
        )
        .await;
        let error = receive(&mut socket).await;
        assert_eq!(error.kind, "error");
        assert_eq!(error.body["code"], "not_found");
    }

    let audio_path = format!("/v1/episodes/{episode_id}/turns/1/audio?t={token}");
    let audio = request(
        address,
        &audio_path,
        &[
            "Range: bytes=0-99",
            &format!("Tailscale-User-Login: {OWNER}"),
        ],
    )
    .await;
    assert_eq!(audio.status, 206);
    assert_eq!(
        audio.headers.get("accept-ranges").map(String::as_str),
        Some("bytes")
    );
    assert!(audio.headers.get("content-range").is_some());
    assert_eq!(
        audio.headers.get("content-type").map(String::as_str),
        Some("audio/wav")
    );
    let expected =
        std::fs::read(fixtures.join("episode_small/Samples/Processed/turn_1_0.wav")).unwrap();
    assert_eq!(audio.body, expected[..100]);

    let wrong = format!("/v1/episodes/{episode_id}/turns/1/audio?t=wrong");
    let wrong = request(
        address,
        &wrong,
        &[&format!("Tailscale-User-Login: {OWNER}")],
    )
    .await;
    assert_eq!(wrong.status, 403);

    for suffix in ["../../secret", "%2E%2E"] {
        let path = format!("/v1/episodes/{episode_id}/stills/{suffix}?t={token}");
        let response = request(address, &path, &[&format!("Tailscale-User-Login: {OWNER}")]).await;
        assert_eq!(response.status, 404, "{suffix}");
    }

    server.abort();
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

async fn connect(url: &str) -> Ws {
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Tailscale-User-Login", OWNER.parse().unwrap());
    connect_async(request).await.unwrap().0
}

async fn assert_rejected(url: &str, login: Option<&str>) {
    let mut request = url.into_client_request().unwrap();
    if let Some(login) = login {
        request
            .headers_mut()
            .insert("Tailscale-User-Login", login.parse().unwrap());
    }
    let error = connect_async(request)
        .await
        .expect_err("upgrade must be rejected");
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status().as_u16(), 403);
        }
        other => panic!("unexpected rejection: {other}"),
    }
}

async fn send(socket: &mut Ws, value: serde_json::Value) {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn receive(socket: &mut Ws) -> Envelope {
    let message = socket.next().await.unwrap().unwrap();
    let Message::Text(text) = message else {
        panic!("expected text frame")
    };
    serde_json::from_str(text.as_str()).unwrap()
}

struct HttpResponse {
    status: u16,
    headers: std::collections::HashMap<String, String>,
    body: Vec<u8>,
}

async fn request(address: std::net::SocketAddr, path: &str, headers: &[&str]) -> HttpResponse {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    for header in headers {
        request.push_str(header);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    let split = bytes
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap();
    let head = String::from_utf8(bytes[..split].to_vec()).unwrap();
    let mut lines = head.lines();
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    HttpResponse {
        status,
        headers,
        body: bytes[split + 4..].to_vec(),
    }
}
