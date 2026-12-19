use futures_util::{SinkExt, StreamExt};
use scriptcast_remote::{AppState, config::Config, http, protocol::Envelope};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

const OWNER: &str = "owner@example.com";
type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

#[tokio::test]
async fn reconnect_replays_only_newer_events_once_and_in_order() {
    let temp = temp_project("reconnect");
    let (url, server) = start_server(&temp, 5000, "slow-tool").await;
    let mut first = connect(&url).await;
    let old_session = hello(&mut first).await;
    let episode_id = episode_id(&mut first).await;
    let plan_id = plan(&mut first, &episode_id).await;
    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":4,"body":{"plan_id":plan_id}}),
    )
    .await;
    let started = receive_kind(&mut first, "job_started").await;
    let job_id = started.body["job_id"].as_str().unwrap().to_owned();
    let first_event = receive_kind(&mut first, "job_line").await;
    let last_seq = first_event.seq.expect("event has a sequence");
    assert_eq!(first_event.body["text"], "started");
    first.close(None).await.unwrap();

    tokio::time::sleep(Duration::from_millis(1200)).await;
    let mut second = connect(&url).await;
    hello(&mut second).await;
    send(
        &mut second,
        serde_json::json!({
            "type":"resume", "id":5,
            "body":{"session_id":old_session,"last_seq":last_seq}
        }),
    )
    .await;
    let replayed = receive_kind(&mut second, "job_line").await;
    assert_eq!(replayed.body["text"], "running");
    assert_eq!(replayed.seq, Some(last_seq + 1));

    send(
        &mut second,
        serde_json::json!({"type":"cancel_job","id":6,"body":{"job_id":job_id}}),
    )
    .await;
    let exited = receive_kind(&mut second, "job_exited").await;
    let changed = receive_kind(&mut second, "episode_changed").await;
    assert_eq!(exited.seq, Some(last_seq + 2));
    assert_eq!(changed.seq, Some(last_seq + 3));
    assert_eq!(exited.body["job_id"], job_id);

    server.abort();
    fs::remove_dir_all(temp).unwrap();
}

#[tokio::test]
async fn a_resume_older_than_the_ring_gets_a_gap_not_partial_replay() {
    let temp = temp_project("gap");
    let (url, server) = start_server(&temp, 50, "many-lines-tool").await;
    let mut first = connect(&url).await;
    let old_session = hello(&mut first).await;
    let episode_id = episode_id(&mut first).await;
    let plan_id = plan(&mut first, &episode_id).await;
    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":4,"body":{"plan_id":plan_id}}),
    )
    .await;
    receive_kind(&mut first, "job_started").await;
    loop {
        let message = receive(&mut first).await;
        if message.kind == "job_exited" || message.kind == "episode_changed" {
            break;
        }
    }
    first.close(None).await.unwrap();

    let mut second = connect(&url).await;
    hello(&mut second).await;
    send(
        &mut second,
        serde_json::json!({
            "type":"resume", "id":5,
            "body":{"session_id":old_session,"last_seq":1}
        }),
    )
    .await;
    let reply = receive(&mut second).await;
    assert_eq!(reply.kind, "replay_gap");
    assert!(reply.body["snapshot"]["jobs"].is_array());
    assert!(reply.body["snapshot"]["episodes"].is_array());

    server.abort();
    fs::remove_dir_all(temp).unwrap();
}

#[tokio::test]
async fn a_session_from_an_old_process_gets_a_gap() {
    let temp = temp_project("restart");
    let (first_url, first_server) = start_server(&temp, 50, "many-lines-tool").await;
    let mut first = connect(&first_url).await;
    let old_session = hello(&mut first).await;
    first.close(None).await.unwrap();
    first_server.abort();

    let (second_url, second_server) = start_server(&temp, 50, "many-lines-tool").await;
    let mut second = connect(&second_url).await;
    hello(&mut second).await;
    send(
        &mut second,
        serde_json::json!({
            "type":"resume", "id":2,
            "body":{"session_id":old_session,"last_seq":0}
        }),
    )
    .await;
    assert_eq!(receive(&mut second).await.kind, "replay_gap");

    second_server.abort();
    fs::remove_dir_all(temp).unwrap();
}

async fn start_server(
    project: &Path,
    ring_events: u64,
    fixture: &str,
) -> (String, tokio::task::JoinHandle<Result<(), std::io::Error>>) {
    let program = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/bin")
        .join(fixture);
    let config = Config {
        port: 0,
        owner_login: OWNER.into(),
        project_roots: vec![project.to_string_lossy().into_owned()],
        ring_events,
        lan: false,
        lan_port: None,
    };
    let state = AppState::new_with_program_override(config, "turn-index", program).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(http::serve(listener, state));
    (format!("ws://{address}/v1/ws"), server)
}

async fn connect(url: &str) -> Ws {
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Tailscale-User-Login", OWNER.parse().unwrap());
    connect_async(request).await.unwrap().0
}

async fn hello(socket: &mut Ws) -> String {
    send(
        socket,
        serde_json::json!({
            "type":"hello","id":1,
            "body":{"protocol":1,"app_version":"test","device":"test"}
        }),
    )
    .await;
    receive_kind(socket, "welcome").await.body["session_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn episode_id(socket: &mut Ws) -> String {
    send(
        socket,
        serde_json::json!({"type":"list_episodes","id":2,"body":{}}),
    )
    .await;
    receive_kind(socket, "episodes").await.body["episodes"][0]["episode_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn plan(socket: &mut Ws, episode_id: &str) -> String {
    send(
        socket,
        serde_json::json!({
            "type":"plan_job","id":3,
            "body":{"episode_id":episode_id,"preset":"turn-index","turns":[]}
        }),
    )
    .await;
    receive_kind(socket, "job_plan").await.body["plan_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn send(socket: &mut Ws, value: serde_json::Value) {
    socket
        .send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn receive(socket: &mut Ws) -> Envelope {
    tokio::time::timeout(Duration::from_secs(15), async {
        let message = socket.next().await.unwrap().unwrap();
        let Message::Text(text) = message else {
            panic!("expected text")
        };
        serde_json::from_str(text.as_str()).unwrap()
    })
    .await
    .expect("websocket response timed out")
}

async fn receive_kind(socket: &mut Ws, kind: &str) -> Envelope {
    loop {
        let envelope = receive(socket).await;
        if envelope.kind == kind {
            return envelope;
        }
    }
}

fn temp_project(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "scriptcast-phase-e-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    fs::copy(source.join("scriptcast.toml"), root.join("scriptcast.toml")).unwrap();
    fs::copy(source.join("script.md"), root.join("script.md")).unwrap();
    copy_dir(&source.join("episode_small"), &root.join("episode_small"));
    root
}

fn copy_dir(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}
