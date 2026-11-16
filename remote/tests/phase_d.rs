use scriptcast_ui::{
    episode::Episode,
    script::{self, ScriptTurn},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[test]
fn phase_d_save_path_is_stale_safe_clip_safe_and_byte_exact() {
    let root = temp_project();
    let episode = Episode::load(&root.join("episode_small")).unwrap();
    let path = episode.script_path.as_ref().unwrap();
    let original =
        b"Alice (00:00)\n[clip:source] Original body.\n\nBob (00:01)\nNext body.\n".to_vec();
    fs::write(path, &original).unwrap();
    let turn = ScriptTurn {
        index: 1,
        turn_id: "turn-1".into(),
        speaker_id: "alice".into(),
        display_name: "Alice".into(),
        header_line: 1,
        body_start: 2,
        body_end: 2,
        body: "[clip:source] Original body.".into(),
    };

    let stale = script::save(&episode, &turn, "[clip:source] Stale edit.", "stale");
    assert!(stale.is_err());
    assert_eq!(fs::read(path).unwrap(), original);

    assert!(script::preserve_clip_tag(&turn.body, "Dropped the tag.").is_err());
    assert_eq!(fs::read(path).unwrap(), original);

    let new_body = "[clip:source] Edited body.\nStill this turn.";
    let expected = script::splice(&original, &turn, new_body).unwrap();
    script::save(&episode, &turn, new_body, &sha256(&original)).unwrap();
    assert_eq!(fs::read(path).unwrap(), expected);

    fs::remove_dir_all(root).unwrap();
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn temp_project() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "scriptcast-phase-d-{}-{}",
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
