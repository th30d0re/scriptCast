use futures_util::{SinkExt, StreamExt};
use scriptcast_remote::{AppState, config::Config, http, protocol::Envelope, turn_id};
use scriptcast_ui::episode::Episode;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::net::TcpStream;
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

const OWNER: &str = "owner@example.com";
type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>;

const MATCHING_SCRIPT: &str = "\
Alice (00:00)
Hello, world.

Bob (00:01)
Two chunks in order.

Alice (00:02)
Not checked yet.
";

const CHANGED_SCRIPT: &str = "\
Alice (00:00)
Hello, rewritten world.

Bob (00:01)
Two chunks in order.

Alice (00:02)
Not checked yet.
";

#[test]
fn turn_id_pin_matches_python() {
    assert_eq!(
        turn_id::compute_turn_id("alice", "Hello world.", 0),
        "66d2dc44b4a72498"
    );
}

#[tokio::test]
async fn marks_turns_stale_when_script_rewritten_after_render() {
    let temp = temp_hashed_episode();
    let script_path = temp.join("script.md");
    fs::write(&script_path, MATCHING_SCRIPT).unwrap();

    let episode = Episode::load(&temp.join("episode_small")).unwrap();
    assert_eq!(turn_id::audio_stale_turns_count(&episode), 0);

    fs::write(&script_path, CHANGED_SCRIPT).unwrap();
    let stale = Episode::load(&temp.join("episode_small")).unwrap();
    let flags = turn_id::audio_stale_flags(&stale);
    assert_eq!(flags, vec![true, false, false]);
    assert_eq!(turn_id::audio_stale_turns_count(&stale), 1);

    let config = Config {
        port: 0,
        owner_login: OWNER.into(),
        project_roots: vec![temp.to_string_lossy().into_owned()],
        ring_events: 500,
        lan: false,
        lan_port: None,
    };
    let state = AppState::new(config).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(http::serve(listener, state));
    let url = format!("ws://{address}/v1/ws");
    let mut ws = connect(&url).await;
    hello(&mut ws).await;

    send(
        &mut ws,
        serde_json::json!({"type":"list_episodes","id":2,"body":{}}),
    )
    .await;
    let episodes = receive(&mut ws).await;
    assert_eq!(episodes.body["episodes"][0]["audio_stale_turns"], 1);

    let episode_id = episodes.body["episodes"][0]["episode_id"]
        .as_str()
        .unwrap()
        .to_owned();
    send(
        &mut ws,
        serde_json::json!({"type":"turns","id":3,"body":{"episode_id":episode_id,"offset":0,"limit":50}}),
    )
    .await;
    let page = receive(&mut ws).await;
    let turns = page.body["turns"].as_array().unwrap();
    assert_eq!(turns[0]["audio_stale"], true);
    assert!(turns[1].get("audio_stale").is_none() || turns[1]["audio_stale"] == false);
    assert!(turns[2].get("audio_stale").is_none() || turns[2]["audio_stale"] == false);

    drop(ws);
    server.abort();
    let _ = fs::remove_dir_all(temp);
}

async fn connect(url: &str) -> Ws {
    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Tailscale-User-Login", OWNER.parse().unwrap());
    connect_async(request).await.unwrap().0
}

async fn hello(ws: &mut Ws) -> String {
    send(
        ws,
        serde_json::json!({
            "type":"hello","id":1,
            "body":{"protocol":1,"app_version":"test","device":"test"}
        }),
    )
    .await;
    let welcome = receive(ws).await;
    assert_eq!(welcome.kind, "welcome");
    welcome.body["session_id"].as_str().unwrap().to_owned()
}

async fn send(ws: &mut Ws, value: serde_json::Value) {
    ws.send(Message::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn receive(ws: &mut Ws) -> Envelope {
    loop {
        let message = ws.next().await.unwrap().unwrap();
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

fn temp_hashed_episode() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "scriptcast-audio-stale-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    fs::copy(source.join("scriptcast.toml"), root.join("scriptcast.toml")).unwrap();
    fs::write(root.join("script.md"), MATCHING_SCRIPT).unwrap();
    copy_dir(&source.join("episode_small"), &root.join("episode_small"));

    let manifest_path = root.join("episode_small/episode_manifest.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest_path).unwrap()).unwrap();
    let ids = turn_id::script_turn_ids(MATCHING_SCRIPT).unwrap();
    for (turn, id) in manifest["turns"].as_array_mut().unwrap().iter_mut().zip(ids) {
        turn["turn_id"] = serde_json::json!(id);
    }
    fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();

    // Keep render_state source_hash in sync with the matching script so Unknown
    // fallback does not fire while turn_ids still match.
    let script_hash = {
        use sha2::{Digest, Sha256};
        Sha256::digest(MATCHING_SCRIPT.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    let state_path = root.join("episode_small/render_state.json");
    let mut state: serde_json::Value =
        serde_json::from_slice(&fs::read(&state_path).unwrap()).unwrap();
    state["source_hash"] = serde_json::json!(script_hash);
    state["source_file"] = serde_json::json!("script.md");
    fs::write(&state_path, serde_json::to_vec_pretty(&state).unwrap()).unwrap();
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
