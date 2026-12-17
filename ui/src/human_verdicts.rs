//! Append-only, audio-bound human verification decisions.

use crate::episode::{Turn, VerificationState};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    SoundsRight,
    AudioWrong,
    Undo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub episode_id: String,
    pub turn_id: String,
    pub turn_index: usize,
    pub verdict: Verdict,
    pub expected_text: String,
    #[serde(default)]
    pub checker_heard: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker_worst_run: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checker_repetition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human_heard: Option<String>,
    pub segment_audio_sha256: Vec<String>,
    pub timestamp: String,
    pub app_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// Script text the user judged; the verdict lapses if the script changes.
    pub expected_text: String,
    pub verdict: Verdict,
    pub human_heard: Option<String>,
}

pub fn expected(turn: &Turn) -> &str {
    turn.verify
        .as_ref()
        .map(|verify| verify.expected.trim())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| turn.first_words.trim())
}

/// The one-line "I heard…" field while it is open.
#[derive(Clone, Debug)]
pub struct Draft {
    pub turn: usize,
    pub text: String,
    /// Opened from the selected-turn card; otherwise it shows in the bubble.
    pub in_card: bool,
    /// Take keyboard focus on the first frame only.
    pub focus: bool,
}

/// Equality for the quick human transcription: case and punctuation do not matter,
/// and punctuation (including a hyphen) separates words.
pub fn same_words(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

fn normalize(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    hash.update(fs::read(path)?);
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn load(path: &Path, warnings: &mut Vec<String>) -> HashMap<(String, Vec<String>), Applied> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return HashMap::new(),
        Err(error) => {
            warnings.push(format!("{}: {error}", path.display()));
            return HashMap::new();
        }
    };
    let mut latest = HashMap::new();
    for (line_no, line) in BufReader::new(file).lines().enumerate() {
        let parsed = line.map_err(|error| error.to_string()).and_then(|line| {
            serde_json::from_str::<Record>(&line).map_err(|error| error.to_string())
        });
        match parsed {
            Ok(record) => {
                let key = (record.turn_id, record.segment_audio_sha256);
                if record.verdict == Verdict::Undo {
                    latest.remove(&key);
                } else {
                    latest.insert(
                        key,
                        Applied {
                            expected_text: record.expected_text,
                            verdict: record.verdict,
                            human_heard: record.human_heard,
                        },
                    );
                }
            }
            Err(error) => warnings.push(format!(
                "{}:{}: malformed human verdict skipped: {error}",
                path.display(),
                line_no + 1
            )),
        }
    }
    latest
}

pub fn apply(turn: &mut Turn, applied: Option<Applied>) {
    turn.human_verdict = applied;
    if let Some(verdict) = &turn.human_verdict {
        turn.verification = match verdict.verdict {
            Verdict::SoundsRight => VerificationState::Passed,
            Verdict::AudioWrong => VerificationState::Failed,
            Verdict::Undo => unreachable!("undo records are removed while loading"),
        };
    }
}

pub fn checker_state(turn: &Turn) -> VerificationState {
    if turn.wav_paths.is_empty() || turn.wav_paths.iter().any(|path| !path.is_file()) {
        VerificationState::MissingAudio
    } else {
        match &turn.verify {
            Some(verify) if verify.failed => VerificationState::Failed,
            Some(_) => VerificationState::Passed,
            None => VerificationState::NotVerified,
        }
    }
}

pub fn append(
    path: &Path,
    training_root: &Path,
    episode_id: &str,
    turn: &Turn,
    verdict: Verdict,
    human_heard: Option<String>,
) -> Result<Record, String> {
    let hashes = turn
        .wav_paths
        .iter()
        .map(|wav| hash_file(wav).map_err(|error| format!("{}: {error}", wav.display())))
        .collect::<Result<Vec<_>, _>>()?;
    if hashes.is_empty() {
        return Err("this turn has no audio to judge".into());
    }
    let verify = turn.verify.as_ref();
    let record = Record {
        episode_id: episode_id.to_owned(),
        turn_id: turn.id.clone(),
        turn_index: turn.index,
        verdict,
        expected_text: expected(turn).to_owned(),
        checker_heard: verify.map(|v| v.heard.clone()).unwrap_or_default(),
        checker_score: verify.and_then(|v| v.score),
        checker_worst_run: verify.and_then(|v| v.worst_run.clone()),
        checker_repetition: verify.and_then(|v| v.repetition.clone()),
        human_heard,
        segment_audio_sha256: hashes.clone(),
        timestamp: chrono::Utc::now().to_rfc3339(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
    };
    if verdict != Verdict::Undo {
        fs::create_dir_all(training_root)
            .map_err(|error| format!("{}: {error}", training_root.display()))?;
        for (wav, hash) in turn.wav_paths.iter().zip(&hashes) {
            let target = training_root.join(format!("{hash}.wav"));
            if !target.is_file() {
                fs::copy(wav, &target).map_err(|error| {
                    format!("{} -> {}: {error}", wav.display(), target.display())
                })?;
            }
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::to_writer(&mut file, &record).map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    Ok(record)
}

pub fn default_training_root() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Library/Application Support/scriptCast/verification_audio")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_ignores_case_punctuation_and_hyphens() {
        assert!(same_words("Well-known, WORDS!", "well known words"));
        assert!(!same_words("one word", "one other word"));
    }
}
