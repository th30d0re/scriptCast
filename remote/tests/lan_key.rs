use scriptcast_remote::{AppState, config::Config, http};
use std::path::PathBuf;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

const OWNER: &str = "owner@example.com";
const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

async fn status(address: std::net::SocketAddr, path: &str, header: Option<&str>) -> u16 {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n");
    if let Some(header) = header {
        request.push_str(header);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    let head = String::from_utf8_lossy(&bytes);
    head.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn lan_listener_requires_the_key_and_ignores_tailscale_header() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    let config = Config {
        port: 0,
        owner_login: OWNER.into(),
        project_roots: vec![fixtures.to_string_lossy().into_owned()],
        ring_events: 5000,
        lan: true,
        lan_port: None,
    };
    let mut state = AppState::new(config).unwrap();
    state.lan_key = Some(KEY.into());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(http::serve_lan(listener, state));

    assert_eq!(status(address, "/v1/health", None).await, 403);
    let forged = format!("Tailscale-User-Login: {OWNER}");
    assert_eq!(status(address, "/v1/health", Some(&forged)).await, 403);
    assert_eq!(status(address, "/v1/health?k=wrong", None).await, 403);
    assert_eq!(status(address, &format!("/v1/health?k={KEY}"), None).await, 200);
    let header = format!("X-ScriptCast-Key: {KEY}");
    assert_eq!(status(address, "/v1/health", Some(&header)).await, 200);
    server.abort();
}
