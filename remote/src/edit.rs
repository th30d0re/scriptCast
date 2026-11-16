use crate::protocol::{EditResultBody, EditTurnBody, TurnTextBody};
use crate::turn_id;
use scriptcast_ui::{
    cli,
    episode::Episode,
    episode_lock,
    script::{self, ScriptTurns},
};
use sha2::{Digest, Sha256};
use std::fs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditErrorKind {
    Busy,
    NotFound,
    Invalid,
    StaleScript,
    Internal,
}

#[derive(Debug)]
pub struct EditError {
    pub kind: EditErrorKind,
    pub message: String,
}

impl EditError {
    fn new(kind: EditErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

pub fn get_turn_text(
    episode_id: &str,
    episode: &Episode,
    index: usize,
) -> Result<TurnTextBody, EditError> {
    // Reads do not take the exclusive episode lock. A torn read is harmless:
    // the response includes script_sha256 and edits re-check it. Holding the
    // lock here made get_turn_text return Busy for the whole render.
    let loaded = load(episode)?;
    let turn = loaded
        .turns
        .iter()
        .find(|turn| turn.index == index)
        .ok_or_else(|| EditError::new(EditErrorKind::NotFound, "turn not found"))?;
    let audio_stale = turn_id::audio_stale_flags(episode)
        .into_iter()
        .zip(episode.turns.iter())
        .find(|(_, manifest)| manifest.index == index)
        .map(|(stale, _)| stale)
        .unwrap_or(false);
    Ok(TurnTextBody {
        episode_id: episode_id.into(),
        index,
        body: turn.body.clone(),
        script_sha256: loaded.script_sha256,
        audio_stale,
    })
}

pub fn edit_turn(
    episode_id: &str,
    episode: &Episode,
    request: EditTurnBody,
) -> Result<EditResultBody, EditError> {
    let _lock = episode_lock::try_lock(&episode.dir)
        .map_err(|cause| EditError::new(EditErrorKind::Busy, cause))?;
    let loaded = load(episode)?;
    if loaded.script_sha256 != request.script_sha256 {
        return Err(EditError::new(
            EditErrorKind::StaleScript,
            "The script changed on disk. Reload to edit.",
        ));
    }
    let turn = loaded
        .turns
        .iter()
        .find(|turn| turn.index == request.index)
        .ok_or_else(|| EditError::new(EditErrorKind::NotFound, "turn not found"))?;
    script::preserve_clip_tag(&turn.body, &request.new_body)
        .map_err(|cause| EditError::new(EditErrorKind::Invalid, cause))?;
    script::save(episode, turn, &request.new_body, &request.script_sha256)
        .map_err(classify_save_error)?;

    let path = episode
        .script_path
        .as_ref()
        .ok_or_else(|| EditError::new(EditErrorKind::Internal, "Script path unavailable"))?;
    let bytes = fs::read(path)
        .map_err(|cause| EditError::new(EditErrorKind::Internal, cause.to_string()))?;
    Ok(EditResultBody {
        episode_id: episode_id.into(),
        index: request.index,
        script_sha256: sha256(&bytes),
    })
}

fn load(episode: &Episode) -> Result<ScriptTurns, EditError> {
    // Use the same ExportCommand resolver and Python-owned turn spans as the desktop.
    // Failure is returned to the client; there is no locally fabricated span or save.
    let resolved = cli::resolve("scriptcast-export", episode.project_root.as_deref(), None)
        .map_err(|cause| EditError::new(EditErrorKind::Internal, cause))?;
    let export = cli::ExportCommand {
        source: resolved.source,
        program: resolved.program,
    };
    script::load_turns(&export, episode)
        .map_err(|cause| EditError::new(EditErrorKind::Internal, cause))
}

fn classify_save_error(message: String) -> EditError {
    let kind = if message.contains("changed on disk") {
        EditErrorKind::StaleScript
    } else {
        EditErrorKind::Invalid
    };
    EditError::new(kind, message)
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
