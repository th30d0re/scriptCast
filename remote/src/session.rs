use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

use crate::{
    AppState,
    edit::{self, EditErrorKind},
    protocol::{
        CancelJobBody, EditTurnBody, Envelope, EpisodeBody, EpisodeSummary, EpisodesBody,
        ErrorBody, ErrorCode, GetTurnTextBody, HelloBody, IncompatibleBody, PROTOCOL, PlanJobBody,
        PlanRestoreBody, RestoreCheckpointBody, ResumeBody, SpeakerBody, StartJobBody, TurnBody,
        TurnPageBody, TurnsBody, WelcomeBody,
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

#[derive(Clone, Default)]
pub struct SessionStore(Arc<Mutex<HashSet<String>>>);

impl SessionStore {
    pub fn insert(&self, session_id: String) {
        self.0
            .lock()
            .expect("session lock poisoned")
            .insert(session_id);
    }

    pub fn contains(&self, session_id: &str) -> bool {
        self.0
            .lock()
            .is_ok_and(|sessions| sessions.contains(session_id))
    }
}

#[derive(Default)]
struct Session {
    session_id: Option<String>,
    audio_token: Option<String>,
    last_delivered_seq: u64,
}

pub async fn run(socket: WebSocket, state: AppState) {
    let (mut sink, mut stream) = socket.split();
    // Writes run apart from reads. A client that has not yet drained a job
    // line must still be able to send cancel; sharing one task deadlocks
    // those two directions.
    let (outbound, mut outbound_rx) = mpsc::channel::<Message>(256);
    let writer = tokio::spawn(async move {
        while let Some(message) = outbound_rx.recv().await {
            if sink.send(message).await.is_err() {
                break;
            }
        }
    });

    let mut session = Session::default();
    // Subscribe only after hello. Subscribing at upgrade consumes events the
    // socket cannot deliver yet, and those lines never reach a later resume.
    let mut events: Option<tokio::sync::broadcast::Receiver<Envelope>> = None;
    loop {
        let event = async {
            match events.as_mut() {
                Some(events) => events.recv().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            biased;
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { break };
                match message {
                    Message::Text(text) => {
                        let replies = match serde_json::from_str::<Envelope>(text.as_str()) {
                            Ok(request) if request.kind == "resume" => {
                                handle_resume(request, &state, &mut session)
                            }
                            Ok(request) => handle(request, &state, &mut session).into_iter().collect(),
                            Err(_) => vec![Envelope::reply(
                                "error", None,
                                ErrorBody { code: ErrorCode::Invalid, message: "invalid envelope".into() },
                            )],
                        };
                        if !enqueue_envelopes(&outbound, replies).await { break; }
                        if session.session_id.is_some() && events.is_none() {
                            events = Some(state.control.subscribe());
                        }
                    }
                    Message::Ping(bytes) => {
                        if outbound.send(Message::Pong(bytes)).await.is_err() { break; }
                    }
                    Message::Close(_) => break,
                    _ => {}
                }
            }
            event = event => {
                match event {
                    Ok(event) => {
                        let Some(seq) = event.seq else { continue };
                        if session.session_id.is_none() || seq <= session.last_delivered_seq {
                            continue;
                        }
                        if !enqueue_envelopes(&outbound, vec![event]).await { break; }
                        session.last_delivered_seq = seq;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        // A fast job can overflow the live channel. Refill from
                        // the ring so the socket does not keep a hole that
                        // only a later resume would repair.
                        let last_seq = session.last_delivered_seq;
                        if let Err(()) = send_replay(&outbound, &state, &mut session, last_seq).await
                        {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
    drop(outbound);
    let _ = writer.await;
}

async fn enqueue_envelopes(outbound: &mpsc::Sender<Message>, replies: Vec<Envelope>) -> bool {
    for reply in replies {
        let Ok(json) = serde_json::to_string(&reply) else {
            return false;
        };
        if outbound.send(Message::Text(json.into())).await.is_err() {
            return false;
        }
    }
    true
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
            state.sessions.insert(session_id.clone());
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

async fn send_replay(
    outbound: &mpsc::Sender<Message>,
    state: &AppState,
    session: &mut Session,
    last_seq: u64,
) -> Result<(), ()> {
    let replies = match state.control.replay_after(last_seq) {
        crate::control::Replay::Events(events) => events,
        crate::control::Replay::Gap => {
            session.last_delivered_seq = state.control.latest_seq();
            vec![replay_gap(None, state)]
        }
    };
    let mut fresh = Vec::new();
    for reply in replies {
        if let Some(seq) = reply.seq {
            if seq <= session.last_delivered_seq {
                continue;
            }
            session.last_delivered_seq = seq;
        }
        fresh.push(reply);
    }
    if enqueue_envelopes(outbound, fresh).await {
        Ok(())
    } else {
        Err(())
    }
}

fn handle_resume(request: Envelope, state: &AppState, session: &mut Session) -> Vec<Envelope> {
    let id = request.id;
    if session.session_id.is_none() {
        return vec![error(id, ErrorCode::Invalid, "hello required")];
    }
    let Ok(body) = serde_json::from_value::<ResumeBody>(request.body) else {
        return vec![error(id, ErrorCode::Invalid, "invalid resume")];
    };
    if !state.sessions.contains(&body.session_id) {
        session.last_delivered_seq = state.control.latest_seq();
        return vec![replay_gap(id, state)];
    }
    match state.control.replay_after(body.last_seq) {
        crate::control::Replay::Events(events) => {
            session.last_delivered_seq = events
                .last()
                .and_then(|event| event.seq)
                .unwrap_or(body.last_seq);
            events
        }
        crate::control::Replay::Gap => {
            session.last_delivered_seq = state.control.latest_seq();
            vec![replay_gap(id, state)]
        }
    }
}

fn replay_gap(id: Option<u64>, state: &AppState) -> Envelope {
    let jobs = state.control.list_jobs(None).body["jobs"].clone();
    let _ = state.registry.rebuild();
    let episodes = episode_summaries(state);
    Envelope::reply(
        "replay_gap",
        id,
        serde_json::json!({"snapshot": {"jobs": jobs, "episodes": episodes}}),
    )
}

fn episode_summaries(state: &AppState) -> Vec<EpisodeSummary> {
    state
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
        .collect()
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
