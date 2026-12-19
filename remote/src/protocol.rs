use serde::{Deserialize, Serialize};

pub const PROTOCOL: u64 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Envelope {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<u64>,
    pub body: serde_json::Value,
}

impl Envelope {
    pub fn reply<T: Serialize>(kind: &str, id: Option<u64>, body: T) -> Self {
        Self {
            kind: kind.into(),
            id,
            seq: None,
            body: serde_json::to_value(body).expect("protocol body is serializable"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HelloBody {
    pub protocol: u64,
    pub app_version: String,
    pub device: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WelcomeBody {
    pub protocol: u64,
    pub server_version: String,
    pub capabilities: Vec<String>,
    pub session_id: String,
    pub audio_token: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ResumeBody {
    pub session_id: String,
    pub last_seq: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IncompatibleBody {
    pub min: u64,
    pub max: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ListEpisodesBody {}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EpisodesBody {
    pub episodes: Vec<EpisodeSummary>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EpisodeSummary {
    pub episode_id: String,
    pub title: String,
    pub turn_count: usize,
    pub total_ms: u64,
    pub rendered_at: Option<String>,
    pub verification: VerificationCounts,
    #[serde(default, skip_serializing_if = "is_zero_usize")]
    pub audio_stale_turns: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerificationCounts {
    pub passed: usize,
    pub failed: usize,
    pub not_verified: usize,
    pub missing_audio: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenEpisodeBody {
    pub episode_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EpisodeBody {
    pub episode_id: String,
    pub title: String,
    pub turn_count: usize,
    pub total_ms: u64,
    pub speakers: Vec<SpeakerBody>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SpeakerBody {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnsBody {
    pub episode_id: String,
    #[serde(default)]
    pub offset: usize,
    #[serde(default)]
    pub limit: Option<usize>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GetTurnTextBody {
    pub episode_id: String,
    pub index: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnTextBody {
    pub episode_id: String,
    pub index: usize,
    pub body: String,
    pub script_sha256: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub audio_stale: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditTurnBody {
    pub episode_id: String,
    pub index: usize,
    pub new_body: String,
    pub script_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EditResultBody {
    pub episode_id: String,
    pub index: usize,
    pub script_sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnPageBody {
    pub episode_id: String,
    pub offset: usize,
    pub turns: Vec<TurnBody>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TurnBody {
    pub index: usize,
    pub id: String,
    pub speaker: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub verification: Verification,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub audio_stale: bool,
}

fn is_zero_usize(value: &usize) -> bool {
    *value == 0
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    Passed,
    Failed,
    NotVerified,
    MissingAudio,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: ErrorCode,
    pub message: String,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotFound,
    Forbidden,
    Incompatible,
    Invalid,
    Internal,
    StalePlan,
    StaleScript,
    Busy,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanJobBody {
    pub episode_id: String,
    pub preset: String,
    #[serde(default)]
    pub turns: Vec<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JobPlanBody {
    pub plan_id: String,
    pub expires_in_s: u64,
    pub command_line: String,
    pub synthesizes: bool,
    pub overwrites: Vec<String>,
    pub checkpoint_files: usize,
    pub checkpoint_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartJobBody {
    pub plan_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CancelJobBody {
    pub job_id: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ListJobsBody {}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ListCheckpointsBody {
    pub episode_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanRestoreBody {
    pub episode_id: String,
    pub checkpoint_id: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RestoreCheckpointBody {
    pub plan_id: String,
}

#[cfg(test)]
mod tests {
    use super::Envelope;
    use std::fs;

    #[test]
    fn all_golden_envelopes_round_trip() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("protocol/fixtures");
        let mut paths = fs::read_dir(&fixtures)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .collect::<Vec<_>>();
        paths.sort();
        assert!(!paths.is_empty());
        for path in paths {
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let envelope: Envelope = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(envelope).unwrap(),
                value,
                "{}",
                path.display()
            );
        }
    }
}
