use scriptcast_ui::{
    episode::{Episode, VerificationState as V},
    human_verdicts::{self, Verdict},
};
use std::{fs, path::PathBuf};

static NEXT_SCRATCH: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "scriptcast-human-verdicts-{}-{}",
            std::process::id(),
            NEXT_SCRATCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let fixture =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/episode_small");
        fs::create_dir_all(path.join("Samples/Processed")).unwrap();
        for name in [
            "episode_manifest.json",
            "render_state.json",
            "TURN_INDEX.csv",
            "stress.json",
        ] {
            fs::copy(fixture.join(name), path.join(name)).unwrap();
        }
        for entry in fs::read_dir(fixture.join("Samples/Processed")).unwrap() {
            let entry = entry.unwrap();
            fs::copy(
                entry.path(),
                path.join("Samples/Processed").join(entry.file_name()),
            )
            .unwrap();
        }
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn append(scratch: &Scratch, verdict: Verdict, heard: Option<String>) {
    let episode = Episode::load(&scratch.0).unwrap();
    human_verdicts::append(
        &scratch.0.join("human_verdicts.jsonl"),
        &scratch.0.join("training"),
        &episode.manifest.episode_id,
        &episode.turns[1],
        verdict,
        heard,
    )
    .unwrap();
}

#[test]
fn verdict_round_trips_and_excludes_failure_count() {
    let scratch = Scratch::new();
    append(&scratch, Verdict::SoundsRight, None);
    let episode = Episode::load(&scratch.0).unwrap();
    assert_eq!(episode.turns[1].verification, V::Passed);
    assert_eq!(episode.count(V::Failed), 0);
    assert_eq!(
        episode.turns[1].human_verdict.as_ref().unwrap().verdict,
        Verdict::SoundsRight
    );
    let unique_hashes = episode.turns[1]
        .audio_hashes
        .iter()
        .collect::<std::collections::HashSet<_>>()
        .len();
    assert_eq!(
        fs::read_dir(scratch.0.join("training")).unwrap().count(),
        unique_hashes
    );
}

#[test]
fn verdict_only_applies_to_the_judged_audio_hashes() {
    let scratch = Scratch::new();
    append(&scratch, Verdict::SoundsRight, None);
    fs::write(
        scratch.0.join("Samples/Processed/turn_2_0.wav"),
        b"replacement audio",
    )
    .unwrap();
    let episode = Episode::load(&scratch.0).unwrap();
    assert_eq!(episode.turns[1].verification, V::Failed);
    assert!(episode.turns[1].human_verdict.is_none());
}

#[test]
fn undo_restores_the_checker_state() {
    let scratch = Scratch::new();
    append(&scratch, Verdict::SoundsRight, None);
    append(&scratch, Verdict::Undo, None);
    let episode = Episode::load(&scratch.0).unwrap();
    assert_eq!(episode.turns[1].verification, V::Failed);
    assert!(episode.turns[1].human_verdict.is_none());
}

#[test]
fn malformed_lines_are_warnings_and_later_lines_still_load() {
    let scratch = Scratch::new();
    fs::write(scratch.0.join("human_verdicts.jsonl"), "not json\n").unwrap();
    append(&scratch, Verdict::SoundsRight, None);
    let episode = Episode::load(&scratch.0).unwrap();
    assert_eq!(episode.turns[1].verification, V::Passed);
    assert!(
        episode
            .warnings
            .iter()
            .any(|warning| warning.contains("malformed human verdict skipped"))
    );
}

#[test]
fn different_human_words_confirm_bad_audio() {
    let scratch = Scratch::new();
    append(
        &scratch,
        Verdict::AudioWrong,
        Some("different words".into()),
    );
    let episode = Episode::load(&scratch.0).unwrap();
    let verdict = episode.turns[1].human_verdict.as_ref().unwrap();
    assert_eq!(episode.turns[1].verification, V::Failed);
    assert_eq!(verdict.human_heard.as_deref(), Some("different words"));
}

#[test]
fn verdict_lapses_when_the_script_text_changes() {
    let scratch = Scratch::new();
    append(&scratch, Verdict::SoundsRight, None);
    let path = scratch.0.join("stress.json");
    let expected = Episode::load(&scratch.0).unwrap().turns[1]
        .verify
        .as_ref()
        .unwrap()
        .expected
        .clone();
    let stress = fs::read_to_string(&path).unwrap();
    fs::write(&path, stress.replace(&expected, "a rewritten line")).unwrap();
    let episode = Episode::load(&scratch.0).unwrap();
    assert_eq!(episode.turns[1].verification, V::Failed);
    assert!(episode.turns[1].human_verdict.is_none());
}
