//! Episode-local acknowledgement state for regenerated or edited turns.

use crate::episode::{Manifest, TurnEntry};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const VERSION: u64 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Document {
    #[serde(default = "version")]
    version: u64,
    #[serde(default)]
    baseline: BTreeSet<String>,
    #[serde(default)]
    verified: BTreeSet<String>,
}

const fn version() -> u64 {
    VERSION
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    path: PathBuf,
    document: Document,
    signatures: Vec<String>,
    error: Option<String>,
}

impl Store {
    /// Test harnesses use an in-memory first-open baseline so checked-in
    /// fixtures remain read-only.
    pub fn baseline(episode_dir: &Path, manifest: &Manifest) -> Self {
        let signatures = manifest.turns.iter().map(signature).collect::<Vec<_>>();
        Self {
            path: episode_dir.join("review_marks.json"),
            document: Document {
                version: VERSION,
                baseline: signatures.iter().cloned().collect(),
                verified: BTreeSet::new(),
            },
            signatures,
            error: None,
        }
    }

    /// Missing state is initialized to the current manifest, so opening an old
    /// episode for the first time never marks every turn as changed.
    pub fn open(episode_dir: &Path, manifest: &Manifest) -> Self {
        let path = episode_dir.join("review_marks.json");
        let signatures = manifest.turns.iter().map(signature).collect::<Vec<_>>();
        let missing = !path.exists();
        let (document, error) = if missing {
            (
                Document {
                    version: VERSION,
                    baseline: signatures.iter().cloned().collect(),
                    verified: BTreeSet::new(),
                },
                None,
            )
        } else {
            match read_document(&path) {
                Ok(document) => (document, None),
                Err(error) => {
                    // A damaged sidecar must not make the entire episode look
                    // changed, and must not be overwritten merely by opening it.
                    (
                        Document {
                            version: VERSION,
                            baseline: signatures.iter().cloned().collect(),
                            verified: BTreeSet::new(),
                        },
                        Some(error),
                    )
                }
            }
        };
        let mut store = Self {
            path,
            document,
            signatures,
            error,
        };
        if missing && let Err(error) = store.write() {
            store.error = Some(error);
        }
        store
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn signature(&self, turn: usize) -> Option<&str> {
        self.signatures.get(turn).map(String::as_str)
    }

    pub fn needs_review(&self, turn: usize, has_done_note: bool) -> bool {
        let Some(signature) = self.signature(turn) else {
            return false;
        };
        has_done_note
            || (!self.document.baseline.contains(signature)
                && !self.document.verified.contains(signature))
    }

    pub fn verify(&mut self, turn: usize) -> Result<(), String> {
        let signature = self
            .signature(turn)
            .ok_or_else(|| format!("turn {turn} has no review signature"))?
            .to_owned();
        self.document.verified.insert(signature);
        self.write()
    }

    pub fn undo(&mut self, turn: usize) -> Result<(), String> {
        let signature = self
            .signature(turn)
            .ok_or_else(|| format!("turn {turn} has no review signature"))?
            .to_owned();
        self.document.verified.remove(&signature);
        self.write()
    }

    fn write(&self) -> Result<(), String> {
        write_document(&self.path, &self.document)
    }
}

pub fn signature(turn: &TurnEntry) -> String {
    let mut segments = turn.segments.iter().collect::<Vec<_>>();
    segments.sort_by_key(|segment| segment.chunk_index);
    let mut digest = Sha256::new();
    for segment in segments {
        digest.update(segment.checksum.as_bytes());
    }
    let hash = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("{}:{hash}", turn.turn_id)
}

pub fn queue(needs_review: &[bool]) -> Vec<usize> {
    needs_review
        .iter()
        .enumerate()
        .filter_map(|(turn, needs)| needs.then_some(turn))
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewRun {
    pub queue: Vec<usize>,
    pub pos: usize,
    pub gap_until: Option<Instant>,
    pub complete: bool,
}

impl ReviewRun {
    pub fn new(queue: Vec<usize>) -> Option<Self> {
        (!queue.is_empty()).then_some(Self {
            queue,
            pos: 0,
            gap_until: None,
            complete: false,
        })
    }

    pub fn current(&self) -> Option<usize> {
        self.queue.get(self.pos).copied()
    }

    pub fn next(&mut self) -> Option<usize> {
        if self.pos + 1 < self.queue.len() {
            self.pos += 1;
            self.current()
        } else {
            None
        }
    }

    pub fn previous(&mut self) -> Option<usize> {
        self.pos = self.pos.saturating_sub(1);
        self.current()
    }

    pub fn begin_gap(&mut self, now: Instant) {
        self.gap_until = Some(now + Duration::from_millis(400));
    }
}

fn read_document(path: &Path) -> Result<Document, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Could not read {}: {error}", path.display()))?;
    let document: Document = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid {}: {error}", path.display()))?;
    if document.version != VERSION {
        return Err(format!(
            "Unsupported review_marks.json version {} (expected {VERSION})",
            document.version
        ));
    }
    Ok(document)
}

fn write_document(path: &Path, document: &Document) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "review_marks.json has no parent directory".to_owned())?;
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = parent.join(format!(".review_marks.json.{suffix}.tmp"));
    let result = (|| {
        let bytes = serde_json::to_vec_pretty(document).map_err(|error| error.to_string())?;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)
            .map_err(|error| format!("Could not create {}: {error}", temp.display()))?;
        file.write_all(&bytes)
            .and_then(|_| file.write_all(b"\n"))
            .and_then(|_| file.sync_all())
            .map_err(|error| format!("Could not write {}: {error}", temp.display()))?;
        fs::rename(&temp, path)
            .map_err(|error| format!("Could not replace {}: {error}", path.display()))
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::episode::{SegmentEntry, TurnEntry};

    fn turn(id: &str, checksums: &[&str]) -> TurnEntry {
        TurnEntry {
            turn_index: 0,
            turn_id: id.into(),
            speaker_id: "speaker".into(),
            source_timestamp: String::new(),
            start_ms: 0,
            end_ms: 1,
            segments: checksums
                .iter()
                .enumerate()
                .map(|(chunk_index, checksum)| SegmentEntry {
                    chunk_index,
                    segment_wav: String::new(),
                    duration_ms: 1,
                    start_ms: 0,
                    end_ms: 1,
                    speech_duration_ms: None,
                    checksum: (*checksum).into(),
                })
                .collect(),
        }
    }

    fn manifest(turns: Vec<TurnEntry>) -> Manifest {
        Manifest {
            schema_version: "1".into(),
            episode_id: "test".into(),
            source_file: String::new(),
            engine: String::new(),
            sample_rate: 48_000,
            created_at: String::new(),
            speakers: Vec::new(),
            turns,
        }
    }

    fn temp_dir() -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("scriptcast-review-marks-{suffix}"));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn signature_changes_with_identity_or_audio_and_orders_chunks() {
        let original = turn("a", &["one", "two"]);
        let mut reversed = original.clone();
        reversed.segments.reverse();
        assert_eq!(signature(&original), signature(&reversed));
        assert_ne!(signature(&original), signature(&turn("b", &["one", "two"])));
        assert_ne!(signature(&original), signature(&turn("a", &["one", "new"])));
    }

    #[test]
    fn queue_preserves_script_order_and_run_moves_both_ways() {
        let mut run = ReviewRun::new(queue(&[false, true, false, true])).unwrap();
        assert_eq!(run.queue, [1, 3]);
        assert_eq!(run.current(), Some(1));
        assert_eq!(run.next(), Some(3));
        assert_eq!(run.previous(), Some(1));
        let now = Instant::now();
        run.begin_gap(now);
        assert_eq!(run.gap_until, Some(now + Duration::from_millis(400)));
    }

    #[test]
    fn missing_file_baselines_then_changed_audio_needs_verify_and_undo() {
        let dir = temp_dir();
        let original = manifest(vec![turn("a", &["one"])]);
        let store = Store::open(&dir, &original);
        assert!(dir.join("review_marks.json").is_file());
        assert!(!store.needs_review(0, false));

        let changed = manifest(vec![turn("a", &["two"])]);
        let mut store = Store::open(&dir, &changed);
        assert!(store.needs_review(0, false));
        assert!(store.needs_review(0, true));
        store.verify(0).unwrap();
        assert!(!store.needs_review(0, false));
        store.undo(0).unwrap();
        assert!(store.needs_review(0, false));
    }
}
