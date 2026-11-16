use axum::extract::ws::{Message, WebSocket};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    AppState,
    edit::{self, EditErrorKind},
    protocol::{
        CancelJobBody, EditTurnBody, Envelope, EpisodeBody, EpisodeSummary, EpisodesBody,
        ErrorBody, ErrorCode, GetTurnTextBody, HelloBody, IncompatibleBody, PROTOCOL, PlanJobBody,
        PlanRestoreBody, RestoreCheckpointBody, SpeakerBody, StartJobBody, TurnBody, TurnPageBody,
        TurnsBody, WelcomeBody,
    },
    registry::{verification_counts, verification_name},
};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default)]
pub struct TokenStore(Arc<Mutex<HashSet<String>>>);

impl TokenStore {
    pub fn insert(&self, token: String) {
        self.0.lock().expect("token lock poisoned").insert(token);
    }

    pub fn contains(&self, token: &str) -> bool {
        self.0.lock().is_ok_and(|tokens| tokens.contains(token))
    }
}

#[derive(Default)]
struct Session {
    session_id: Option<String>,
    audio_token: Option<String>,
}

pub async fn run(mut socket: WebSocket, state: AppState) {
    let mut session = Session::default();
    let mut events = state.control.subscribe();
    loop {
        tokio::select! {
            incoming = socket.next() => {
                let Some(Ok(message)) = incoming else { break };
                match message {
                    Message::Text(text) => {
                        let reply = match serde_json::from_str::<Envelope>(text.as_str()) {
                            Ok(request) => handle(request, &state, &mut session),
                            Err(_) => Some(Envelope::reply(
                                "error", None,
                                ErrorBody { code: ErrorCode::Invalid, message: "invalid envelope".into() },
                            )),
                        };
                        if let Some(reply) = reply {
                            let Ok(json) = serde_json::to_string(&reply) else { break };
                            if socket.send(Message::Text(json.into())).await.is_err() { break; }
                        }
                    }
                    Message::Ping(bytes) => {
                        if socket.send(Message::Pong(bytes)).await.is_err() { break; }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            event = events.recv() => {
                match event {
                    Ok(event) => {
                        let Ok(json) = serde_json::to_string(&event) else { break };
                        if socket.send(Message::Text(json.into())).await.is_err() { break; }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

fn handle(request: Envelope, state: &AppState, session: &mut Session) -> Option<Envelope> {
    let id = request.id;
    let reply = match request.kind.as_str() {
        "hello" => {
            let Ok(hello) = serde_json::from_value::<HelloBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid hello"));
            };
            if hello.protocol != PROTOCOL {
                return Some(Envelope::reply(
                    "incompatible",
                    id,
                    IncompatibleBody {
                        min: PROTOCOL,
                        max: PROTOCOL,
                    },
                ));
            }
            let session_id = unique("session");
            let audio_token = unique("audio");
            state.tokens.insert(audio_token.clone());
            session.session_id = Some(session_id.clone());
            session.audio_token = Some(audio_token.clone());
            Envelope::reply(
                "welcome",
                id,
                WelcomeBody {
                    protocol: PROTOCOL,
                    server_version: env!("CARGO_PKG_VERSION").into(),
                    capabilities: vec!["read".into(), "edit".into()],
                    session_id,
                    audio_token,
                },
            )
        }
        "list_episodes" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            if let Err(cause) = state.registry.rebuild() {
                eprintln!("registry rebuild failed: {cause}");
                return Some(error(id, ErrorCode::Internal, "registry rebuild failed"));
            }
            let episodes = state
                .registry
                .list()
                .into_iter()
                .map(|entry| EpisodeSummary {
                    episode_id: entry.id,
                    title: entry.episode.manifest.episode_id.clone(),
                    turn_count: entry.episode.turns.len(),
                    total_ms: entry.episode.total_ms,
                    rendered_at: entry.episode.rendered_at.clone(),
                    verification: verification_counts(&entry.episode),
                })
                .collect();
            Envelope::reply("episodes", id, EpisodesBody { episodes })
        }
        "open_episode" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Some(episode_id) = request
                .body
                .get("episode_id")
                .and_then(|value| value.as_str())
            else {
                return Some(error(id, ErrorCode::Invalid, "episode_id is required"));
            };
            let Some(entry) = state.registry.get(episode_id) else {
                return Some(error(id, ErrorCode::NotFound, "episode not found"));
            };
            Envelope::reply(
                "episode",
                id,
                EpisodeBody {
                    episode_id: entry.id,
                    title: entry.episode.manifest.episode_id.clone(),
                    turn_count: entry.episode.turns.len(),
                    total_ms: entry.episode.total_ms,
                    speakers: entry
                        .episode
                        .speakers
                        .iter()
                        .map(|speaker| SpeakerBody {
                            id: speaker.id.clone(),
                            name: speaker.name.clone(),
                        })
                        .collect(),
                },
            )
        }
        "turns" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<TurnsBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid turns request"));
            };
            let Some(entry) = state.registry.get(&body.episode_id) else {
                return Some(error(id, ErrorCode::NotFound, "episode not found"));
            };
            let limit = body.limit.unwrap_or(50).min(200);
            let turns = entry
                .episode
                .turns
                .iter()
                .skip(body.offset)
                .take(limit)
                .map(|turn| TurnBody {
                    index: turn.index,
                    id: turn.id.clone(),
                    speaker: entry.episode.speakers[turn.speaker_idx].name.clone(),
                    start_ms: turn.start_ms,
                    end_ms: turn.end_ms,
                    text: turn.first_words.clone(),
                    verification: verification_name(turn.verification),
                })
                .collect();
            Envelope::reply(
                "turn_page",
                id,
                TurnPageBody {
                    episode_id: entry.id,
                    offset: body.offset,
                    turns,
                },
            )
        }
        "get_turn_text" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<GetTurnTextBody>(request.body) else {
                return Some(error(
                    id,
                    ErrorCode::Invalid,
                    "invalid get_turn_text request",
                ));
            };
            let Some(entry) = state.registry.get(&body.episode_id) else {
                return Some(error(id, ErrorCode::NotFound, "episode not found"));
            };
            match edit::get_turn_text(&entry.id, &entry.episode, body.index) {
                Ok(body) => Envelope::reply("turn_text", id, body),
                Err(cause) => return Some(edit_error(id, cause)),
            }
        }
        "edit_turn" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<EditTurnBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid edit_turn request"));
            };
            let Some(entry) = state.registry.get(&body.episode_id) else {
                return Some(error(id, ErrorCode::NotFound, "episode not found"));
            };
            match edit::edit_turn(&entry.id, &entry.episode, body) {
                Ok(body) => {
                    let _ = state.registry.rebuild();
                    Envelope::reply("edit_result", id, body)
                }
                Err(cause) => return Some(edit_error(id, cause)),
            }
        }
        "plan_job" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<PlanJobBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid plan_job request"));
            };
            state.control.plan_job(id, body)
        }
        "start_job" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<StartJobBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid start_job request"));
            };
            state.control.start_job(id, &body.plan_id)
        }
        "cancel_job" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<CancelJobBody>(request.body) else {
                return Some(error(id, ErrorCode::Invalid, "invalid cancel_job request"));
            };
            return state.control.cancel_job(id, &body.job_id);
        }
        "list_jobs" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            state.control.list_jobs(id)
        }
        "list_checkpoints" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Some(episode_id) = request.body.get("episode_id").and_then(|v| v.as_str()) else {
                return Some(error(id, ErrorCode::Invalid, "episode_id is required"));
            };
            state.control.list_checkpoints(id, episode_id)
        }
        "plan_restore" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<PlanRestoreBody>(request.body) else {
                return Some(error(
                    id,
                    ErrorCode::Invalid,
                    "invalid plan_restore request",
                ));
            };
            state
                .control
                .plan_restore(id, &body.episode_id, &body.checkpoint_id)
        }
        "restore_checkpoint" => {
            if session.session_id.is_none() {
                return Some(error(id, ErrorCode::Invalid, "hello required"));
            }
            let Ok(body) = serde_json::from_value::<RestoreCheckpointBody>(request.body) else {
                return Some(error(
                    id,
                    ErrorCode::Invalid,
                    "invalid restore_checkpoint request",
                ));
            };
            return state.control.restore(id, &body.plan_id);
        }
        _ => error(id, ErrorCode::Invalid, "unknown message type"),
    };
    Some(reply)
}

fn error(id: Option<u64>, code: ErrorCode, message: &str) -> Envelope {
    Envelope::reply(
        "error",
        id,
        ErrorBody {
            code,
            message: message.into(),
        },
    )
}

fn edit_error(id: Option<u64>, cause: edit::EditError) -> Envelope {
    let code = match cause.kind {
        EditErrorKind::Busy => ErrorCode::Busy,
        EditErrorKind::NotFound => ErrorCode::NotFound,
        EditErrorKind::Invalid => ErrorCode::Invalid,
        EditErrorKind::StaleScript => ErrorCode::StaleScript,
        EditErrorKind::Internal => ErrorCode::Internal,
    };
    error(id, code, &cause.message)
}

fn unique(kind: &str) -> String {
    let count = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let digest = Sha256::digest(format!("{kind}:{nanos}:{count}:{}", std::process::id()));
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
