//! Port of `scriptcast.parser._compute_turn_id` / `_clean_text` / transcript scan.
use regex::Regex;
use scriptcast_ui::episode::Episode;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::sync::OnceLock;

/// Stable identity for a turn: who says it and what they say.
///
/// Mirrors `scriptcast/parser.py` `_compute_turn_id`:
/// `sha256(f"{speaker_id}:{clean_text}" + optional `:{occurrence}`)[:16]`.
pub fn compute_turn_id(speaker_id: &str, clean_text: &str, occurrence: u32) -> String {
    let mut payload = format!("{speaker_id}:{clean_text}");
    if occurrence != 0 {
        payload = format!("{payload}:{occurrence}");
    }
    let digest = Sha256::digest(payload.as_bytes());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Mirrors `scriptcast/parser.py` `_clean_text`.
pub fn clean_text(raw_text: &str) -> String {
    let tag_re = tag_re();
    let formatting_re = formatting_re();
    // Python `_TAG_RE.split` keeps capturing-group delimiters in the result.
    let mut parts = Vec::new();
    let mut last = 0;
    for mat in tag_re.find_iter(raw_text) {
        if mat.start() > last {
            parts.push(&raw_text[last..mat.start()]);
        }
        parts.push(mat.as_str());
        last = mat.end();
    }
    if last < raw_text.len() || parts.is_empty() {
        parts.push(&raw_text[last..]);
    }
    let mut out = String::new();
    for (index, part) in parts.iter().enumerate() {
        if index % 2 == 1 {
            out.push_str(part);
        } else {
            out.push_str(&formatting_re.replace_all(part, ""));
        }
    }
    out.trim().to_string()
}

fn speaker_id(display_name: &str) -> String {
    display_name
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
}

/// Parse a transcript and return turn_ids in script order (same as Python `parse_transcript`).
pub fn script_turn_ids(transcript: &str) -> Result<Vec<String>, String> {
    let speaker_re = speaker_re();
    let html_comment_re = html_comment_re();
    let whitespace_re = whitespace_re();

    let mut ids = Vec::new();
    let mut seen: HashMap<(String, String), u32> = HashMap::new();
    let mut current_display: Option<String> = None;
    let mut current_body_lines: Vec<String> = Vec::new();

    let flush = |ids: &mut Vec<String>,
                 seen: &mut HashMap<(String, String), u32>,
                 display: &mut Option<String>,
                 body_lines: &mut Vec<String>| {
        let Some(display_name) = display.take() else {
            return;
        };
        let body_text = body_lines.join("\n");
        body_lines.clear();
        let without_comments = html_comment_re.replace_all(&body_text, " ");
        let raw_text = whitespace_re
            .replace_all(&without_comments, " ")
            .trim()
            .to_string();
        let cleaned = clean_text(&raw_text);
        let sid = speaker_id(&display_name);
        let key = (sid.clone(), cleaned.clone());
        let occurrence = *seen.get(&key).unwrap_or(&0);
        seen.insert(key, occurrence + 1);
        ids.push(compute_turn_id(&sid, &cleaned, occurrence));
    };

    for line in transcript.lines() {
        if let Some(caps) = speaker_re.captures(line) {
            flush(
                &mut ids,
                &mut seen,
                &mut current_display,
                &mut current_body_lines,
            );
            current_display = Some(caps["display_name"].trim().to_string());
            current_body_lines.clear();
            continue;
        }
        if current_display.is_none() {
            continue;
        }
        current_body_lines.push(line.to_string());
    }
    flush(
        &mut ids,
        &mut seen,
        &mut current_display,
        &mut current_body_lines,
    );

    if ids.is_empty() {
        return Err("No speaker turns found in transcript".into());
    }
    Ok(ids)
}

pub enum StaleCheck {
    /// One flag per manifest turn, in manifest order.
    PerTurn(Vec<bool>),
    /// Script missing or not in `Speaker (mm:ss)` form; caller may use `script_in_sync`.
    Unknown,
}

/// Per-manifest-turn stale flags: script turn_id ≠ rendered `turn_id`.
pub fn check_audio_stale(script: Option<&str>, manifest_turn_ids: &[String]) -> StaleCheck {
    let Some(script) = script else {
        return StaleCheck::Unknown;
    };
    match script_turn_ids(script) {
        // Match by id, not position: the renderer reuses audio for any turn
        // whose id still exists, so an inserted turn must not shift the rest.
        Ok(script_ids) => {
            let current: std::collections::HashSet<&String> = script_ids.iter().collect();
            StaleCheck::PerTurn(
                manifest_turn_ids
                    .iter()
                    .map(|manifest_id| !current.contains(manifest_id))
                    .collect(),
            )
        }
        Err(_) => StaleCheck::Unknown,
    }
}

/// Resolve stale flags for an episode: prefer turn_id compare, else `script_in_sync`.
pub fn audio_stale_flags(episode: &Episode) -> Vec<bool> {
    let script = episode
        .script_path
        .as_ref()
        .and_then(|path| fs::read_to_string(path).ok());
    let ids: Vec<String> = episode.turns.iter().map(|turn| turn.id.clone()).collect();
    match check_audio_stale(script.as_deref(), &ids) {
        StaleCheck::PerTurn(flags) => flags,
        StaleCheck::Unknown => {
            if episode.script_in_sync == Some(false) {
                vec![true; episode.turns.len()]
            } else {
                vec![false; episode.turns.len()]
            }
        }
    }
}

pub fn audio_stale_turns_count(episode: &Episode) -> usize {
    audio_stale_flags(episode)
        .into_iter()
        .filter(|stale| *stale)
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pins_known_python_turn_id_pair() {
        // From `scriptcast/parser.py` `_compute_turn_id("alice", "Hello world.", 0)`.
        assert_eq!(
            compute_turn_id("alice", "Hello world.", 0),
            "66d2dc44b4a72498"
        );
        assert_eq!(
            compute_turn_id("alice", "Hello world.", 1),
            "11d95b5d4602f5b1"
        );
        assert_eq!(clean_text("**Hello** world."), "Hello world.");
        assert_eq!(
            compute_turn_id("alice", &clean_text("**Hello** world."), 0),
            "66d2dc44b4a72498"
        );
    }

    #[test]
    fn script_turn_ids_match_python_parse() {
        let script = "\
Alice (00:00)
Hello, world.

Bob (00:01)
Two chunks in order.

Alice (00:02)
Not checked yet.
";
        assert_eq!(
            script_turn_ids(script).unwrap(),
            vec![
                "d2a328d196e0532c".to_string(),
                "1248000bce3f4cad".to_string(),
                "b538054b6683b120".to_string(),
            ]
        );
    }
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(\[[^\]]*\])").expect("tag regex"))
}

fn formatting_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*\*?|__?").expect("formatting regex"))
}

fn speaker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*(?P<display_name>.+?)\s*\((?P<timestamp>\d{1,3}:\d{2})\)\s*$")
            .expect("speaker regex")
    })
}

fn html_comment_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").expect("html comment regex"))
}

fn whitespace_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("whitespace regex"))
}
