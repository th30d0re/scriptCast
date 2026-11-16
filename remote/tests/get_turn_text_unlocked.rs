use scriptcast_remote::edit;
use scriptcast_ui::{episode::Episode, episode_lock};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCRIPT: &str = "\
Alice (00:00)
Hello, world.

Bob (00:01)
Two chunks in order.

Alice (00:02)
Not checked yet.
";

/// Holding the exclusive episode lock must not block get_turn_text reads.
#[test]
fn get_turn_text_succeeds_while_episode_lock_held() {
    let temp = temp_project();
    let episode = Episode::load(&temp.join("episode_small")).unwrap();
    let _lock = episode_lock::try_lock(&episode.dir).expect("hold exclusive episode lock");

    let text = edit::get_turn_text("fixture", &episode, 0)
        .expect("get_turn_text must succeed while the episode lock is held");
    assert!(!text.body.is_empty(), "turn body should be non-empty");
    assert!(!text.script_sha256.is_empty());

    // Exclusive lock is still held — edit_turn should still report Busy.
    let busy = edit::edit_turn(
        "fixture",
        &episode,
        scriptcast_remote::protocol::EditTurnBody {
            episode_id: "fixture".into(),
            index: 0,
            new_body: "Hello, rewritten.".into(),
            script_sha256: text.script_sha256.clone(),
        },
    );
    assert!(
        matches!(
            busy.as_ref().map_err(|e| e.kind),
            Err(edit::EditErrorKind::Busy)
        ),
        "edit_turn must still require the exclusive lock; got {busy:?}"
    );

    let _ = fs::remove_dir_all(temp);
}

fn temp_project() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "scriptcast-turn-text-lock-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    fs::copy(source.join("scriptcast.toml"), root.join("scriptcast.toml")).unwrap();
    fs::write(root.join("script.md"), SCRIPT).unwrap();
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
