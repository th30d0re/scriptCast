//! Minimal router client shared by the AI sidebar (R7) and stage scroll view (R8).
//! The Laya router (R1) is not built yet; `JsonlQueueClient` only queues.
//! Keep this module small: both features submit through the same trait
//! without importing each other's UI code.

use std::io::Write as _;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How a request was entered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Typed,
    Voice,
    /// A stage-frame selection from the R8 scroll view; `text` holds the
    /// JSON of a [`SelectionContext`].
    Selection,
}

/// One submission to the router.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouterRequest {
    pub id: u64,
    pub text: String,
    pub source: Source,
    /// Episode directory open when the request was made, if any.
    pub episode: Option<PathBuf>,
    pub submitted_at: String,
}

/// The frames a user picked in the stage scroll view (R8), with the turns
/// and cues they belong to. `turn_ids` is deduplicated in frame order;
/// `cue_ids` and `frame_paths` keep frame order. It travels as the JSON
/// `text` of a [`RouterRequest`] with `source: Selection`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionContext {
    pub episode: String,
    pub turn_ids: Vec<String>,
    pub cue_ids: Vec<String>,
    pub frame_paths: Vec<PathBuf>,
}

impl RouterRequest {
    /// Wrap a stage selection: `text` is the JSON of `context` so one
    /// queue line stays a single `RouterRequest` for every source.
    pub fn selection(
        id: u64,
        context: &SelectionContext,
        episode: Option<PathBuf>,
        submitted_at: String,
    ) -> Self {
        Self {
            id,
            text: serde_json::to_string(context).unwrap_or_default(),
            source: Source::Selection,
            episode,
            submitted_at,
        }
    }

    /// The selection this request carries, if it is one and parses.
    pub fn selection_context(&self) -> Option<SelectionContext> {
        if self.source != Source::Selection {
            return None;
        }
        serde_json::from_str(&self.text).ok()
    }
}

/// Timestamp for new requests; fixed under the snapshot harness so queue
/// lines stay deterministic in tests.
pub fn now_string() -> String {
    if crate::FIXED_CLOCK.load(std::sync::atomic::Ordering::Relaxed) {
        return "2026-01-01T00:00:00Z".into();
    }
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// What the client did with a request.
#[derive(Clone, Debug, PartialEq)]
pub enum Delivery {
    Queued,
    Failed(String),
}

/// The router's only dependency from its callers.
pub trait RouterClient {
    fn submit(&mut self, request: &RouterRequest) -> Delivery;
    /// Short label shown under the composer.
    fn describe(&self) -> String;
}

/// Appends each request as one JSON line. R1's router will consume the file.
pub struct JsonlQueueClient {
    pub path: PathBuf,
}

/// R8's original name for the queue client; kept so both branches merge
/// without renaming every call site.
pub type JsonlQueue = JsonlQueueClient;

impl JsonlQueueClient {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    /// `$SCRIPTCAST_ROUTER_QUEUE`, else `<data dir>/router/queue.jsonl`.
    pub fn default_path() -> PathBuf {
        if let Some(path) = std::env::var_os("SCRIPTCAST_ROUTER_QUEUE") {
            return PathBuf::from(path);
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join("Library/Application Support/ScriptCast/router/queue.jsonl")
    }
}

impl RouterClient for JsonlQueueClient {
    fn submit(&mut self, request: &RouterRequest) -> Delivery {
        let write = || -> std::io::Result<()> {
            if let Some(parent) = self.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let line = serde_json::to_string(request).map_err(std::io::Error::other)?;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?;
            writeln!(file, "{line}")
        };
        match write() {
            Ok(()) => Delivery::Queued,
            Err(error) => Delivery::Failed(error.to_string()),
        }
    }
    fn describe(&self) -> String {
        "queue only, router not built (R1)".into()
    }
}

/// Keeps requests in memory; used by the headless harness and tests.
#[derive(Default)]
pub struct MemoryClient {
    pub requests: Vec<RouterRequest>,
}

impl RouterClient for MemoryClient {
    fn submit(&mut self, request: &RouterRequest) -> Delivery {
        self.requests.push(request.clone());
        Delivery::Queued
    }
    fn describe(&self) -> String {
        "queue only, router not built (R1)".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch_queue() -> (PathBuf, JsonlQueueClient) {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir()
            .join(format!("scriptcast-router-{n}"))
            .join("nested/queue.jsonl");
        let queue = JsonlQueueClient::new(path.clone());
        (path, queue)
    }

    fn context() -> SelectionContext {
        SelectionContext {
            episode: "fixture-ep".into(),
            turn_ids: vec!["turn-1".into()],
            cue_ids: vec!["intro".into()],
            frame_paths: vec![PathBuf::from("SceneA_intro.png")],
        }
    }

    fn selection_request(id: u64) -> RouterRequest {
        RouterRequest::selection(
            id,
            &context(),
            Some(PathBuf::from("/episodes/fixture-ep")),
            "2026-01-01T00:00:00Z".into(),
        )
    }

    #[test]
    fn selection_request_carries_context_as_json_text() {
        let request = selection_request(7);
        assert_eq!(request.source, Source::Selection);
        assert_eq!(request.selection_context(), Some(context()));
        let typed = RouterRequest {
            id: 8,
            text: "hello".into(),
            source: Source::Typed,
            episode: None,
            submitted_at: "2026-01-01T00:00:00Z".into(),
        };
        assert_eq!(typed.selection_context(), None);
    }

    #[test]
    fn jsonl_queue_appends_one_parseable_line_per_submit() {
        let (path, mut queue) = scratch_queue();
        assert_eq!(queue.submit(&selection_request(1)), Delivery::Queued);
        assert_eq!(queue.submit(&selection_request(2)), Delivery::Queued);
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "one line per submit, never a rewrite: {text}"
        );
        for (line, id) in lines.iter().zip([1, 2]) {
            let parsed: RouterRequest = serde_json::from_str(line).unwrap();
            assert_eq!(parsed.id, id);
            assert_eq!(parsed.selection_context(), Some(context()));
        }
        let _ = std::fs::remove_dir_all(path.ancestors().nth(2).unwrap());
    }

    #[test]
    fn memory_client_keeps_requests_in_order() {
        let mut client = MemoryClient::default();
        assert_eq!(client.submit(&selection_request(1)), Delivery::Queued);
        assert_eq!(client.requests.len(), 1);
        assert_eq!(client.requests[0].selection_context(), Some(context()));
        assert!(!client.describe().is_empty());
    }
}
