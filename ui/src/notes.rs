//! Episode-local review notes stored in `notes.json`.
//!
//! Every mutation reloads the file and changes one note by id. This keeps edits
//! made by an agent (or another open app) intact, including fields this version
//! of the UI does not know about.

use crate::agent_send::{self, Agent, BriefInput, BriefNote, Run, RunState};
use crate::episode::Episode;
use crate::{dictate, theme as t, view};
use eframe::egui::{self, Align, Layout, Sense};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const VERSION: u64 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Note {
    pub id: String,
    pub turn_id: String,
    pub turn: usize,
    pub offset_ms: u64,
    pub ms: u64,
    pub speaker: String,
    pub line: String,
    pub text: String,
    pub status: String,
    pub created: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Note {
    pub fn is_open(&self) -> bool {
        self.status == "open"
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.status.as_str(), "done" | "verified")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Document {
    version: u64,
    notes: Vec<Note>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: VERSION,
            notes: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub note: Note,
    pub turn_idx: Option<usize>,
    pub ms: u64,
    pub offset_ms: u64,
    pub line_changed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Store {
    path: PathBuf,
    notes: Vec<Note>,
    stamp: Option<Stamp>,
    error: Option<String>,
}

impl Store {
    pub fn open(episode_dir: &Path) -> Self {
        let mut store = Self {
            path: episode_dir.join("notes.json"),
            ..Self::default()
        };
        store.reload();
        store
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn open_count(&self) -> usize {
        self.notes.iter().filter(|note| note.is_open()).count()
    }

    pub fn reload_if_changed(&mut self) -> bool {
        let stamp = file_stamp(&self.path);
        if stamp != self.stamp {
            self.reload();
            true
        } else {
            false
        }
    }

    pub fn reload(&mut self) {
        self.stamp = file_stamp(&self.path);
        match read_document(&self.path) {
            Ok(doc) => {
                self.notes = doc.notes;
                self.error = None;
            }
            Err(error) => {
                self.notes.clear();
                self.error = Some(error);
            }
        }
    }

    pub fn add(&mut self, note: Note) -> Result<(), String> {
        self.mutate(|doc| {
            if doc.notes.iter().any(|item| item.id == note.id) {
                return Err(format!("note {} already exists", note.id));
            }
            doc.notes.push(note);
            Ok(())
        })
    }

    pub fn edit(&mut self, id: &str, text: String) -> Result<(), String> {
        self.change(id, |note| note.text = text)
    }

    pub fn set_status(&mut self, id: &str, status: &str) -> Result<(), String> {
        if !matches!(status, "open" | "done" | "verified") {
            return Err(format!("invalid note status {status}"));
        }
        let status = status.to_owned();
        self.change(id, |note| note.status = status)
    }

    /// A turn acknowledgement consumes only completed notes. Open feedback is
    /// intentionally left for the editing workflow.
    pub fn verify_done_for_turn(&mut self, turn_id: &str) -> Result<Vec<String>, String> {
        let mut changed = Vec::new();
        self.mutate(|doc| {
            for note in &mut doc.notes {
                if note.turn_id == turn_id && note.status == "done" {
                    note.status = "verified".into();
                    changed.push(note.id.clone());
                }
            }
            Ok(())
        })?;
        Ok(changed)
    }

    pub fn restore_verified(&mut self, ids: &[String]) -> Result<(), String> {
        self.mutate(|doc| {
            for note in &mut doc.notes {
                if ids.contains(&note.id) && note.status == "verified" {
                    note.status = "done".into();
                }
            }
            Ok(())
        })
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        self.mutate(|doc| {
            let before = doc.notes.len();
            doc.notes.retain(|note| note.id != id);
            if doc.notes.len() == before {
                Err(format!("note {id} no longer exists"))
            } else {
                Ok(())
            }
        })
    }

    fn change(&mut self, id: &str, change: impl FnOnce(&mut Note)) -> Result<(), String> {
        self.mutate(|doc| {
            let note = doc
                .notes
                .iter_mut()
                .find(|note| note.id == id)
                .ok_or_else(|| format!("note {id} no longer exists"))?;
            change(note);
            Ok(())
        })
    }

    fn mutate(
        &mut self,
        change: impl FnOnce(&mut Document) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut doc = read_document(&self.path)?;
        change(&mut doc)?;
        write_document(&self.path, &doc)?;
        self.reload();
        Ok(())
    }

    pub fn resolved(&self, episode: &Episode) -> Vec<Resolved> {
        let mut notes = self
            .notes
            .iter()
            .cloned()
            .map(|note| resolve(note, episode))
            .collect::<Vec<_>>();
        notes.sort_by_key(|note| (note.ms, note.note.created.clone(), note.note.id.clone()));
        notes
    }
}

fn file_stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(Stamp {
        modified: metadata.modified().ok(),
        len: metadata.len(),
    })
}

fn read_document(path: &Path) -> Result<Document, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Document::default());
        }
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };
    let doc: Document = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid {}: {error}", path.display()))?;
    if doc.version != VERSION {
        return Err(format!(
            "Unsupported notes.json version {} (expected {VERSION})",
            doc.version
        ));
    }
    Ok(doc)
}

fn write_document(path: &Path, doc: &Document) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "notes.json has no parent directory".to_owned())?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("notes.json");
    let temp = parent.join(format!(".{name}.{}.tmp", unique_suffix()));
    let result = (|| {
        let bytes = serde_json::to_vec_pretty(doc).map_err(|error| error.to_string())?;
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
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn resolve(note: Note, episode: &Episode) -> Resolved {
    if let Some((turn_idx, turn)) = episode
        .turns
        .iter()
        .enumerate()
        .find(|(_, turn)| turn.id == note.turn_id)
    {
        let duration = turn.end_ms.saturating_sub(turn.start_ms);
        let offset_ms = note.offset_ms.min(duration);
        Resolved {
            ms: turn.start_ms.saturating_add(offset_ms),
            offset_ms,
            note,
            turn_idx: Some(turn_idx),
            line_changed: false,
        }
    } else {
        let fallback_idx = episode
            .turns
            .iter()
            .position(|turn| note.ms >= turn.start_ms && note.ms <= turn.end_ms);
        let offset_ms = fallback_idx
            .map(|idx| note.ms.saturating_sub(episode.turns[idx].start_ms))
            .unwrap_or(0);
        Resolved {
            ms: note.ms,
            offset_ms,
            note,
            turn_idx: fallback_idx,
            line_changed: true,
        }
    }
}

pub fn excerpt(text: &str) -> String {
    let words = text.split_whitespace().take(14).collect::<Vec<_>>();
    let mut excerpt = words.join(" ");
    if text.split_whitespace().nth(14).is_some() {
        excerpt.push('…');
    }
    excerpt
}

pub fn new_id() -> String {
    format!("note-{}", unique_suffix())
}

pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

#[derive(Clone, Debug)]
pub struct Composer {
    pub note: Note,
    pub is_new: bool,
    focus: bool,
}

#[derive(Debug, Default)]
pub struct NotesUi {
    pub store: Option<Store>,
    pub composer: Option<Composer>,
    pub open_only: bool,
    delete_confirm: Option<String>,
    pub notice: Option<String>,
    dictate: dictate::Dictation,
    send_confirm: bool,
    send_error: Option<String>,
    run: Option<Run>,
    /// N is held: when it was pressed, and whether it started a recording.
    hold: Option<(std::time::Instant, bool)>,
}

/// A press this long counts as "hold to dictate" instead of a tap.
pub const HOLD_TO_DICTATE: std::time::Duration = std::time::Duration::from_millis(350);

pub struct AgentControls<'a> {
    pub selected: &'a mut Agent,
    pub installed: &'a [(Agent, PathBuf)],
    pub busy: bool,
    pub edited_count: usize,
}

#[derive(Default)]
pub struct NotesOutcome {
    pub jump: Option<Resolved>,
    pub regenerate: bool,
}

impl NotesUi {
    pub fn open(&mut self, episode_dir: &Path) {
        let same_episode = self.store.as_ref().is_some_and(|store| store.path == episode_dir.join("notes.json"));
        self.store = Some(Store::open(episode_dir));
        self.composer = None;
        self.open_only = true;
        self.delete_confirm = None;
        self.notice = None;
        self.send_confirm = false;
        // A reload must not kill an agent that is still working on the notes.
        let running = self
            .run
            .as_mut()
            .is_some_and(|run| matches!(run.poll(), RunState::Running { .. }));
        if !running && !same_episode {
            self.send_error = None;
            self.run = None;
        }
    }

    pub fn poll(&mut self) -> bool {
        self.store.as_mut().is_some_and(Store::reload_if_changed)
    }

    pub fn open_count(&self) -> usize {
        self.store.as_ref().map_or(0, Store::open_count)
    }

    pub fn begin(&mut self, note: Note) {
        self.composer = Some(Composer {
            note,
            is_new: true,
            focus: true,
        });
    }

    pub fn warm_dictation(&mut self, project: Option<&Path>, ctx: &egui::Context) {
        self.dictate.warm(project, ctx);
    }

    pub fn holding(&self) -> bool {
        self.hold.is_some()
    }

    /// N went down and opened the composer. Holding it will dictate.
    pub fn hold_begin(&mut self) {
        self.hold = Some((std::time::Instant::now(), false));
    }

    /// Call every frame while `holding`. `down` is whether N is still pressed.
    /// Past the hold threshold the composer starts recording; releasing N stops
    /// and transcribes into the note.
    pub fn hold_tick(&mut self, down: bool, ctx: &egui::Context) {
        let Some((since, started)) = self.hold else {
            return;
        };
        if self.composer.is_none() {
            // The composer closed under a held key; nothing left to dictate into.
            self.hold = None;
            return;
        }
        if !down {
            if started {
                self.dictate.finish();
            }
            self.hold = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
        if !started && since.elapsed() >= HOLD_TO_DICTATE && self.composer.is_some() {
            use crate::dictate::State;
            match self.dictate.state {
                State::Idle | State::Error => {
                    self.dictate.toggle(ctx);
                    self.hold = Some((since, true));
                }
                // Phonon is still loading, or off: keep waiting while N is held.
                State::Disabled => self.dictate.toggle(ctx),
                _ => {}
            }
        }
    }

    /// The turn whose quoted line is still blank because its text was loading.
    pub fn turn_awaiting_line(&self) -> Option<&str> {
        let note = &self.composer.as_ref()?.note;
        note.line.is_empty().then_some(note.turn_id.as_str())
    }

    pub fn fill_line(&mut self, line: String) {
        if let Some(composer) = &mut self.composer {
            composer.note.line = line;
        }
    }

    pub fn composer_open(&self) -> bool {
        self.composer.is_some()
    }

    /// Start (or load Phonon for) dictation into the open composer.
    pub fn start_dictation(&mut self, ctx: &egui::Context) {
        self.dictate.toggle(ctx);
    }

    /// Close the composer without saving, dropping any recording.
    pub fn cancel_composer(&mut self) {
        self.composer = None;
        self.dictate.cancel();
        self.hold = None;
    }

    pub fn show_composer(&mut self, ctx: &egui::Context) {
        if self.composer.is_none() {
            return;
        }
        if let Some(text) = self.dictate.poll(ctx) {
            let composer = self.composer.as_mut().unwrap();
            if !composer.note.text.is_empty() && !composer.note.text.ends_with(char::is_whitespace)
            {
                composer.note.text.push(' ');
            }
            composer.note.text.push_str(&text);
        }
        let mut save = false;
        let mut cancel = false;
        let mut toggle_dictate = false;
        let dictate_state = self.dictate.state;
        let dictate_error = self.dictate.error.clone();
        let dictate_label = match dictate_state {
            dictate::State::Disabled | dictate::State::Idle | dictate::State::Error => {
                "● Dictate".to_owned()
            }
            dictate::State::Loading | dictate::State::Starting => "Loading Phonon…".to_owned(),
            dictate::State::Recording => {
                let seconds = self.dictate.elapsed().as_secs();
                format!("■ Stop {}:{:02}", seconds / 60, seconds % 60)
            }
            dictate::State::Transcribing => "Transcribing…".to_owned(),
        };
        let dictate_enabled = matches!(
            dictate_state,
            dictate::State::Idle | dictate::State::Error | dictate::State::Recording
        );
        let composer = self.composer.as_mut().unwrap();
        let title = if composer.is_new {
            "Note at playhead"
        } else {
            "Edit note"
        };
        egui::Window::new("Note composer")
            .id(egui::Id::new("note_composer"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            // Centred when it opens, then free to drag.
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .movable(true)
            .fixed_size(egui::vec2(540.0, 0.0))
            .frame(
                egui::Frame::new()
                    .fill(t::bg_raised())
                    .stroke(egui::Stroke::new(t::BORDER, t::border_default()))
                    .corner_radius(t::RADIUS_DIALOG as u8)
                    .inner_margin(egui::Margin::same(t::SPACE_14 as i8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // The red dot is the only window control: it cancels, like Esc.
                    let (dot, response) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), Sense::click());
                    ui.painter()
                        .circle_filled(dot.center(), 6.0, t::status_failed());
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Cancel note")
                    });
                    if response.on_hover_text("Cancel (Esc)").clicked() {
                        cancel = true;
                    }
                    ui.label(t::text(title, t::BUTTON, t::note()));
                });
                ui.separator();
                ui.add_space(t::SPACE_6);
                let quote = egui::Frame::new()
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::NONE)
                    .inner_margin(egui::Margin {
                        left: t::SPACE_12 as i8,
                        right: 0,
                        top: 0,
                        bottom: 0,
                    });
                let quote_response = quote.show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · Turn {} · {}",
                            view::time(composer.note.ms),
                            composer.note.turn,
                            composer.note.speaker
                        ))
                        .font(t::bold(t::SECONDARY))
                        .color(t::note()),
                    );
                    ui.label(t::text(&composer.note.line, t::SECONDARY, t::text_muted()));
                });
                let quote_rect = quote_response.response.rect;
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        quote_rect.left_top(),
                        egui::pos2(quote_rect.left() + 3.0, quote_rect.bottom()),
                    ),
                    0.0,
                    t::note(),
                );
                ui.add_space(t::SPACE_12);
                let response = ui.add_enabled(
                    dictate_enabled,
                    egui::Button::new(t::text(&dictate_label, t::BUTTON, t::text_primary()))
                        .fill(t::bg_control())
                        .stroke(egui::Stroke::new(t::BORDER, t::note()))
                        .corner_radius(t::RADIUS_CONTROL as u8),
                );
                toggle_dictate = response.clicked();
                if let Some(error) = &dictate_error {
                    ui.label(t::text(error, t::CAPTION, t::status_failed()));
                }
                ui.add_space(t::SPACE_8);
                let id = egui::Id::new("note_composer_text");
                let response = ui.add_sized(
                    [ui.available_width(), 150.0],
                    egui::TextEdit::multiline(&mut composer.note.text)
                        .id(id)
                        .desired_width(f32::INFINITY)
                        .hint_text("Your note…"),
                );
                if composer.focus {
                    response.request_focus();
                    composer.focus = false;
                }
                ui.add_space(t::SPACE_10);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    save = ui
                        .add_enabled(
                            !composer.note.text.trim().is_empty(),
                            egui::Button::new(
                                egui::RichText::new("Save note")
                                    .font(t::bold(t::BUTTON))
                                    .color(egui::Color32::from_rgb(35, 30, 20)),
                            )
                            .fill(egui::Color32::from_rgb(245, 220, 164))
                            .corner_radius(t::RADIUS_CONTROL as u8),
                        )
                        .clicked();
                    cancel |= t::secondary_button(ui, "Cancel", None, true).clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        t::command_hint(ui, " Return to save · Esc cancel");
                    });
                });
            });
        if toggle_dictate {
            self.dictate.toggle(ctx);
        }
        save |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
            && !composer.note.text.trim().is_empty();
        cancel |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if cancel {
            self.dictate.cancel();
            self.composer = None;
        } else if save {
            let composer = self.composer.as_ref().unwrap();
            let result = if composer.is_new {
                self.store
                    .as_mut()
                    .ok_or("No episode notes store".to_owned())
                    .and_then(|store| store.add(composer.note.clone()))
            } else {
                self.store
                    .as_mut()
                    .ok_or("No episode notes store".to_owned())
                    .and_then(|store| store.edit(&composer.note.id, composer.note.text.clone()))
            };
            match result {
                Ok(()) => {
                    self.notice = Some("Note saved".into());
                    self.dictate.cancel();
                    self.composer = None;
                }
                Err(error) => self.notice = Some(error),
            }
        }
    }

    pub fn show_panel(
        &mut self,
        ui: &mut egui::Ui,
        episode: &Episode,
        controls: AgentControls<'_>,
    ) -> NotesOutcome {
        let mut jump = None;
        ui.heading(
            egui::RichText::new(format!("Notes {}", self.open_count()))
                .font(t::bold(t::SECTION_TITLE)),
        );
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.open_only, true, "Open");
            ui.selectable_value(&mut self.open_only, false, "All");
        });
        let regenerate = self.show_agent_row(ui, episode, controls);
        ui.separator();
        if let Some(notice) = &self.notice {
            ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
        }
        let Some(store) = self.store.as_ref() else {
            ui.label(t::text("No episode loaded", t::BODY, t::text_muted()));
            return NotesOutcome { jump, regenerate };
        };
        if let Some(error) = store.error() {
            ui.colored_label(t::status_failed(), error);
            ui.label(t::text(
                "The file will not be overwritten.",
                t::SECONDARY,
                t::text_muted(),
            ));
            return NotesOutcome { jump, regenerate };
        }
        let notes = store
            .resolved(episode)
            .into_iter()
            .filter(|resolved| !self.open_only || resolved.note.is_open())
            .collect::<Vec<_>>();
        if notes.is_empty() {
            ui.label(t::text(
                if self.open_only {
                    "No open notes"
                } else {
                    "No notes yet"
                },
                t::BODY,
                t::text_muted(),
            ));
            return NotesOutcome { jump, regenerate };
        }
        let mut status = None;
        let mut edit = None;
        let mut delete = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for resolved in notes {
                    let note = &resolved.note;
                    let frame = egui::Frame::new()
                        .fill(t::bg_raised())
                        .corner_radius(t::RADIUS_CONTROL as u8)
                        .inner_margin(egui::Margin::same(t::SPACE_10 as i8));
                    frame.show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let header = ui
                            .horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(view::time(resolved.ms))
                                        .font(t::mono(t::NUMERIC))
                                        .color(if note.is_open() {
                                            t::note()
                                        } else {
                                            t::text_subtle()
                                        }),
                                );
                                ui.label(t::text(
                                    format!("Turn {:03} · {}", note.turn, note.speaker),
                                    t::SECONDARY,
                                    t::text_muted(),
                                ));
                                if resolved.line_changed {
                                    ui.colored_label(t::status_failed(), "line changed");
                                }
                                if note.status == "verified" {
                                    ui.colored_label(t::status_passed(), "✓ verified");
                                } else if note.is_finished() {
                                    ui.colored_label(t::text_subtle(), "✓ done");
                                }
                            })
                            .response;
                        let body = ui.add(
                            egui::Label::new(t::text(&note.text, t::BODY, t::text_primary()))
                                .wrap()
                                .sense(Sense::click()),
                        );
                        let line = ui.add(
                            egui::Label::new(t::text(&note.line, t::SECONDARY, t::text_subtle()))
                                .wrap()
                                .sense(Sense::click()),
                        );
                        ui.horizontal(|ui| {
                            if t::secondary_button(
                                ui,
                                if note.is_open() { "Done" } else { "Reopen" },
                                None,
                                true,
                            )
                            .clicked()
                            {
                                status = Some((
                                    note.id.clone(),
                                    if note.is_open() { "done" } else { "open" },
                                ));
                            }
                            if t::secondary_button(ui, "Edit", None, true).clicked() {
                                edit = Some(note.clone());
                            }
                            let confirming = self.delete_confirm.as_deref() == Some(&note.id);
                            if t::secondary_button(
                                ui,
                                if confirming { "Delete now" } else { "Delete" },
                                None,
                                true,
                            )
                            .clicked()
                            {
                                if confirming {
                                    delete = Some(note.id.clone());
                                } else {
                                    self.delete_confirm = Some(note.id.clone());
                                }
                            }
                        });
                        if header.clicked() || body.clicked() || line.clicked() {
                            jump = Some(resolved.clone());
                        }
                    });
                    ui.add_space(t::SPACE_8);
                }
            });
        if let Some((id, next)) = status {
            self.notice = self
                .store
                .as_mut()
                .and_then(|store| store.set_status(&id, next).err());
        }
        if let Some(note) = edit {
            self.composer = Some(Composer {
                note,
                is_new: false,
                focus: true,
            });
        }
        if let Some(id) = delete {
            self.notice = self
                .store
                .as_mut()
                .and_then(|store| store.delete(&id).err());
            self.delete_confirm = None;
        }
        NotesOutcome { jump, regenerate }
    }

    fn show_agent_row(
        &mut self,
        ui: &mut egui::Ui,
        episode: &Episode,
        controls: AgentControls<'_>,
    ) -> bool {
        let mut regenerate = false;
        let open_count = self.open_count();
        let installed_path = |agent| {
            controls
                .installed
                .iter()
                .find(|(candidate, _)| *candidate == agent)
                .map(|(_, path)| path.clone())
        };
        if installed_path(*controls.selected).is_none()
            && let Some((agent, _)) = controls.installed.first()
        {
            *controls.selected = *agent;
        }
        let state = self.run.as_mut().map(Run::poll);
        let active = matches!(state, Some(RunState::Running { .. }));

        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("notes_agent")
                .selected_text(controls.selected.label())
                .show_ui(ui, |ui| {
                    for agent in Agent::ALL {
                        let installed = installed_path(agent).is_some();
                        let response = ui.add_enabled(
                            installed,
                            egui::Button::selectable(
                                *controls.selected == agent,
                                agent.label(),
                            ),
                        );
                        if response.clicked() {
                            *controls.selected = agent;
                        }
                        if !installed {
                            response.on_disabled_hover_text("not installed");
                        }
                    }
                });

            let disabled_reason = if open_count == 0 {
                Some("There are no open notes")
            } else if controls.installed.is_empty() {
                Some("No supported agent is installed")
            } else if active {
                Some("An agent is already running")
            } else if controls.busy {
                Some("Wait for the current job or script edit to finish")
            } else {
                None
            };
            let response = ui.add_enabled(
                disabled_reason.is_none(),
                egui::Button::new(format!("Send {open_count} open notes")),
            );
            if let Some(reason) = disabled_reason {
                response.clone().on_disabled_hover_text(reason);
            }
            if response.clicked() {
                self.send_confirm = true;
            }
        });

        match state {
            Some(RunState::Running { started }) => {
                let run = self.run.as_ref().unwrap();
                let elapsed = started.elapsed().as_secs();
                ui.horizontal(|ui| {
                    ui.label(t::text(
                        format!(
                            "Running {}… {:02}:{:02}",
                            run.agent().label(),
                            elapsed / 60,
                            elapsed % 60
                        ),
                        t::SECONDARY,
                        t::text_muted(),
                    ));
                    if t::secondary_button(ui, "Stop", None, true).clicked() {
                        run.stop();
                    }
                });
            }
            Some(RunState::Finished { code, log }) => {
                let agent = self.run.as_ref().unwrap().agent();
                ui.horizontal(|ui| {
                    ui.label(t::text(
                        format!("{} finished (exit {code})", agent.label()),
                        t::SECONDARY,
                        if code == 0 {
                            t::text_muted()
                        } else {
                            t::status_failed()
                        },
                    ));
                    if t::secondary_button(ui, "Open log", None, true).clicked()
                        && let Err(error) = Command::new("open").arg("-R").arg(&log).spawn()
                    {
                        self.send_error = Some(format!("Could not reveal log: {error}"));
                    }
                });
                ui.label(t::text(
                    agent_send::log_tail(&log),
                    t::CAPTION,
                    t::text_subtle(),
                ));
                regenerate = regenerate_button(ui, code, controls.edited_count, controls.busy);
            }
            Some(RunState::Failed(error)) => {
                ui.label(t::text(error, t::CAPTION, t::status_failed()));
            }
            None => {}
        }
        if let Some(error) = &self.send_error {
            ui.label(t::text(error, t::CAPTION, t::status_failed()));
        }

        if self.send_confirm {
            let cwd = agent_send::agent_cwd(episode.script_path.as_deref(), &episode.dir);
            let mut send = false;
            let mut cancel = false;
            egui::Modal::new(egui::Id::new("send_notes_agent"))
                .backdrop_color(t::bg_scrim())
                .frame(
                    egui::Frame::new()
                        .fill(t::bg_raised())
                        .stroke(egui::Stroke::new(t::BORDER, t::border_default()))
                        .corner_radius(t::RADIUS_DIALOG as u8)
                        .inner_margin(t::DIALOG_PADDING),
                )
                .show(ui.ctx(), |ui| {
                    ui.set_width(t::DIALOG_WIDTH - t::DIALOG_PADDING * 2.0);
                    ui.label(t::heading(
                        format!(
                            "Send {open_count} open notes to {}?",
                            controls.selected.label()
                        ),
                        t::DIALOG_TITLE,
                    ));
                    ui.label(format!(
                        "It will edit the script text in {} and may mark notes done.",
                        cwd.display()
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        send = ui.button("Send").clicked();
                        cancel = t::secondary_button(ui, "Cancel", None, true).clicked();
                    });
                });
            if cancel {
                self.send_confirm = false;
            } else if send {
                self.send_confirm = false;
                let input = BriefInput {
                    episode_id: episode.manifest.episode_id.clone(),
                    episode_dir: episode.dir.clone(),
                    script_path: episode.script_path.clone(),
                    notes: self
                        .store
                        .as_ref()
                        .map(|store| {
                            store
                                .notes
                                .iter()
                                .map(|note| BriefNote {
                                    turn: note.turn,
                                    turn_id: note.turn_id.clone(),
                                    time: brief_time(note.ms),
                                    speaker: note.speaker.clone(),
                                    line: note.line.clone(),
                                    text: note.text.clone(),
                                    id: note.id.clone(),
                                    status: note.status.clone(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                };
                let result = installed_path(*controls.selected)
                    .ok_or_else(|| format!("{} is not installed", controls.selected.label()))
                    .and_then(|program| {
                        Run::start(
                            *controls.selected,
                            program,
                            agent_send::build_brief(&input),
                            cwd,
                            &episode.dir,
                        )
                    });
                match result {
                    Ok(run) => {
                        self.send_error = None;
                        self.run = Some(run);
                    }
                    Err(error) => self.send_error = Some(error),
                }
            }
        }
        regenerate
    }
}

fn regenerate_button(ui: &mut egui::Ui, code: i32, count: usize, busy: bool) -> bool {
    code == 0 && count > 0 && !busy
        && t::primary_button(ui, &format!("Regenerate {count} edited turns"), None, true).clicked()
}

fn brief_time(ms: u64) -> String {
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) as f64 / 1000.0;
    format!("{minutes:02}:{seconds:04.1}")
}

fn unique_suffix() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{nanos:x}-{:x}-{:x}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::episode::{Manifest, Speaker, Turn, VerificationState};

    #[test]
    fn hold_ends_when_the_composer_is_gone() {
        let ctx = egui::Context::default();
        let mut notes = NotesUi::default();
        assert!(!notes.holding());
        notes.hold_begin();
        assert!(notes.holding());
        // Still down and past the threshold, but no composer is open: stop holding
        // instead of recording or swallowing keys.
        notes.hold = Some((std::time::Instant::now() - HOLD_TO_DICTATE * 2, false));
        notes.hold_tick(true, &ctx);
        assert!(!notes.holding());
    }

    #[test]
    fn finished_agent_offers_regeneration_only_for_successful_edits() {
        use egui_kittest::{Harness, kittest::Queryable};
        for (code, count, busy, expected) in [
            (Some(0), 2, false, true), (Some(0), 0, false, false),
            (Some(3), 2, false, false), (Some(0), 2, true, false),
            (None, 2, false, false),
        ] {
            let mut notes = NotesUi::default();
            notes.run = code.map(|code| Run::finished_for_test(code, PathBuf::new()));
            let mut selected = Agent::Claude;
            let episode = episode();
            let mut fonts = false;
            let mut harness = Harness::builder().build_ui(move |ui| {
                if !fonts {
                    t::apply(ui.ctx());
                    fonts = true;
                    return;
                }
                notes.show_panel(ui, &episode, AgentControls {
                    selected: &mut selected, installed: &[], busy, edited_count: count,
                });
            });
            harness.run_steps(3);
            assert_eq!(harness.query_by_label("Regenerate 2 edited turns").is_some(), expected);
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("scriptcast-notes-{name}-{}", unique_suffix()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn note(id: &str) -> Note {
        Note {
            id: id.into(),
            turn_id: "turn-a".into(),
            turn: 141,
            offset_ms: 6000,
            ms: 16_000,
            speaker: "Ada".into(),
            line: "a line".into(),
            text: "late".into(),
            status: "open".into(),
            created: "2026-12-10T16:20:00Z".into(),
            extra: Map::new(),
        }
    }

    fn store_with_one() -> (PathBuf, Store) {
        let dir = temp_dir("store");
        let mut store = Store::open(&dir);
        store.add(note("one")).unwrap();
        (dir, store)
    }

    #[test]
    fn missing_file_is_empty() {
        let dir = temp_dir("missing");
        let store = Store::open(&dir);
        assert!(store.notes.is_empty());
        assert!(store.error().is_none());
        assert!(!dir.join("notes.json").exists());
    }

    #[test]
    fn add_edit_status_and_delete() {
        let (dir, mut store) = store_with_one();
        store.edit("one", "re-voice".into()).unwrap();
        store.set_status("one", "done").unwrap();
        assert_eq!(store.notes[0].text, "re-voice");
        assert_eq!(store.notes[0].status, "done");
        store.delete("one").unwrap();
        assert!(store.notes.is_empty());
        assert!(dir.join("notes.json").exists());
    }

    #[test]
    fn verifying_a_turn_transitions_done_but_not_open_notes() {
        let (dir, mut store) = store_with_one();
        let mut done = note("done");
        done.status = "done".into();
        store.add(done).unwrap();
        let changed = store.verify_done_for_turn("turn-a").unwrap();
        assert_eq!(changed, ["done"]);
        assert_eq!(store.notes[0].status, "open");
        assert_eq!(store.notes[1].status, "verified");
        store.restore_verified(&changed).unwrap();
        assert_eq!(store.notes[1].status, "done");
        assert!(dir.join("notes.json").is_file());
    }

    #[test]
    fn external_edit_is_merged_and_unknown_fields_survive() {
        let (dir, mut store) = store_with_one();
        let path = dir.join("notes.json");
        let mut value: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["agent"] = Value::String("kept".into());
        value["notes"][0]["ticket"] = Value::Number(7.into());
        value["notes"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::to_value(note("external")).unwrap());
        fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
        store.set_status("one", "done").unwrap();
        let after: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(after["agent"], "kept");
        assert_eq!(after["notes"][0]["ticket"], 7);
        assert!(
            after["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n["id"] == "external")
        );
    }

    #[test]
    fn corrupt_and_unknown_version_are_never_overwritten() {
        for bytes in [b"not json".as_slice(), br#"{"version":2,"notes":[]}"#] {
            let dir = temp_dir("invalid");
            let path = dir.join("notes.json");
            fs::write(&path, bytes).unwrap();
            let before = fs::read(&path).unwrap();
            let mut store = Store::open(&dir);
            assert!(store.error().is_some());
            assert!(store.add(note("nope")).is_err());
            assert_eq!(fs::read(path).unwrap(), before);
        }
    }

    fn episode() -> Episode {
        Episode {
            dir: PathBuf::new(),
            als_path: None,
            project_root: None,
            script_path: None,
            script_in_sync: None,
            voices_path: None,
            manifest: Manifest {
                schema_version: String::new(),
                episode_id: String::new(),
                source_file: String::new(),
                engine: String::new(),
                sample_rate: 48_000,
                created_at: String::new(),
                speakers: vec![],
                turns: vec![],
            },
            rendered_at: None,
            total_ms: 30_000,
            speakers: vec![Speaker {
                id: "ada".into(),
                name: "Ada".into(),
                engine: String::new(),
                colour_idx: 0,
            }],
            turns: vec![Turn {
                index: 141,
                id: "turn-a".into(),
                speaker_idx: 0,
                start_ms: 10_000,
                end_ms: 15_000,
                first_words: "line".into(),
                wav_paths: vec![],
                audio_hashes: vec![],
                verify: None,
                verification: VerificationState::Passed,
                human_verdict: None,
            }],
            warnings: vec![],
            stress_mtime: None,
            read_along: Default::default(),
            clip_transcripts: Default::default(),
            stress_ensemble: Default::default(),
        }
    }

    #[test]
    fn position_resolves_id_clamps_offset_and_falls_back_when_changed() {
        let ep = episode();
        let current = resolve(note("one"), &ep);
        assert_eq!(
            (
                current.turn_idx,
                current.offset_ms,
                current.ms,
                current.line_changed
            ),
            (Some(0), 5000, 15_000, false)
        );
        let mut changed = note("old");
        changed.turn_id = "removed".into();
        changed.ms = 12_500;
        let changed = resolve(changed, &ep);
        assert_eq!(
            (
                changed.turn_idx,
                changed.offset_ms,
                changed.ms,
                changed.line_changed
            ),
            (Some(0), 2500, 12_500, true)
        );
    }
}
