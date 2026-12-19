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
async fn phase_c_job_control_contract() {
    let temp = temp_project();
    let fixture_program =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bin/slow-tool");
    let config = Config {
        port: 0,
        owner_login: OWNER.into(),
        project_roots: vec![temp.to_string_lossy().into_owned()],
        ring_events: 5000,
        lan: false,
        lan_port: None,
    };
    let state = AppState::new_with_program_override(config, "turn-index", fixture_program).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(http::serve(listener, state));
    let url = format!("ws://{address}/v1/ws");
    let mut first = connect(&url).await;
    let first_session = hello(&mut first).await;
    let episode_id = episode_id(&mut first).await;

    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":2,"body":{"plan_id":"missing"}}),
    )
    .await;
    assert_eq!(receive(&mut first).await.body["code"], "stale_plan");
    send(
        &mut first,
        serde_json::json!({"type":"list_jobs","id":3,"body":{}}),
    )
    .await;
    assert!(
        receive(&mut first).await.body["jobs"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let stale_plan = plan(&mut first, &episode_id, 4).await;
    let render_state = temp.join("episode_small/render_state.json");
    let original = fs::read(&render_state).unwrap();
    fs::write(&render_state, [original.as_slice(), b"\n"].concat()).unwrap();
    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":5,"body":{"plan_id":stale_plan}}),
    )
    .await;
    assert_eq!(receive(&mut first).await.body["code"], "stale_plan");
    fs::write(&render_state, original).unwrap();

    let first_plan = plan(&mut first, &episode_id, 6).await;
    let second_plan = plan(&mut first, &episode_id, 7).await;
    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":8,"body":{"plan_id":first_plan}}),
    )
    .await;
    let started = receive_kind(&mut first, "job_started").await;
    let job_id = started.body["job_id"].as_str().unwrap().to_owned();
    let line = receive_kind(&mut first, "job_line").await;
    assert_eq!(line.body["text"], "started");
    assert!(line.seq.is_some());
    assert!(
        temp.join("episode_small/_backups/ui")
            .read_dir()
            .unwrap()
            .any(|entry| { entry.unwrap().path().join("checkpoint.json").is_file() }),
        "checkpoint must be published before child output"
    );

    send(
        &mut first,
        serde_json::json!({"type":"start_job","id":9,"body":{"plan_id":second_plan}}),
    )
    .await;
    assert_eq!(receive_kind(&mut first, "error").await.body["code"], "busy");

    let mut second = connect(&url).await;
    hello(&mut second).await;
    // Resume covers the line if it was published before this socket subscribed.
    send(
        &mut second,
        serde_json::json!({
            "type":"resume","id":10,
            "body":{"session_id":first_session,"last_seq":line.seq.unwrap()}
        }),
    )
    .await;
    send(
        &mut second,
        serde_json::json!({"type":"list_jobs","id":13,"body":{}}),
    )
    .await;
    let mut saw_jobs = false;
    let mut later_line = None;
    while !saw_jobs || later_line.is_none() {
        let message = receive(&mut second).await;
        if message.kind == "jobs" {
            assert!(
                message.body["jobs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|job| { job["job_id"] == job_id && job["state"] == "running" })
            );
            saw_jobs = true;
        } else if message.kind == "job_line" && message.body["text"] == "running" {
            later_line = Some(message);
        }
    }
    let later_line = later_line.unwrap();
    assert_eq!(later_line.body["job_id"], job_id);
    assert_eq!(later_line.body["text"], "running");

    send(
        &mut first,
        serde_json::json!({"type":"cancel_job","id":11,"body":{"job_id":job_id}}),
    )
    .await;
    let exited = receive_kind(&mut first, "job_exited").await;
    assert_eq!(exited.body["canceled"], true);
    let second_exit = receive_kind(&mut second, "job_exited").await;
    assert_eq!(second_exit.body["job_id"], job_id);

    server.abort();
    let _ = fs::remove_dir_all(temp);
}

async fn plan(socket: &mut Ws, episode_id: &str, id: u64) -> String {
    send(
        socket,
        serde_json::json!({
            "type":"plan_job", "id":id,
            "body":{"episode_id":episode_id,"preset":"turn-index","turns":[]}
        }),
    )
    .await;
    let reply = receive_kind(socket, "job_plan").await;
    assert_eq!(reply.body["expires_in_s"], 120);
    reply.body["plan_id"].as_str().unwrap().to_owned()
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
    let welcome = receive_kind(socket, "welcome").await;
    welcome.body["session_id"].as_str().unwrap().to_owned()
}

async fn episode_id(socket: &mut Ws) -> String {
    send(
        socket,
        serde_json::json!({"type":"list_episodes","id":12,"body":{}}),
    )
    .await;
    receive_kind(socket, "episodes").await.body["episodes"][0]["episode_id"]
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

fn temp_project() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "scriptcast-phase-c-{}-{}",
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
