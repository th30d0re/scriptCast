//! Right-hand inspector panel (design screen 03). Phase B ships one mode,
//! Selected turn (376 px); Phase C adds Verification (436) and Job runner
//! (510) — `InspectorMode::width` is where those land.

use crate::{
    Transport,
    editing::{self, EditMode, Editing},
    read_along, view,
};
use crate::{clip_transcripts::ClipTurn, episode::Episode, script, theme as t};
use eframe::egui::{self, Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorMode {
    SelectedTurn,
    Verification,
    Jobs,
    Notes,
}
impl InspectorMode {
    pub fn width(self) -> f32 {
        match self {
            Self::SelectedTurn => t::INSPECTOR_WIDTH_SELECTED_TURN,
            Self::Verification => t::INSPECTOR_WIDTH_VERIFICATION,
            Self::Jobs => t::INSPECTOR_WIDTH_JOB_RUNNER,
            Self::Notes => t::INSPECTOR_WIDTH_JOB_RUNNER,
        }
    }
    /// Width for the review row: a persisted override, else this mode's default,
    /// clamped between `INSPECTOR_MIN` and `INSPECTOR_MAX_FRACTION` of the row.
    pub fn panel_width(self, custom: Option<f32>, row_width: f32) -> f32 {
        let desired = custom.unwrap_or_else(|| self.width());
        let max = (row_width * t::INSPECTOR_MAX_FRACTION).max(t::INSPECTOR_MIN);
        desired.clamp(t::INSPECTOR_MIN, max).min(row_width)
    }
    fn title(self) -> &'static str {
        match self {
            Self::SelectedTurn => "Selected turn",
            Self::Verification => "Verification",
            Self::Jobs => "Job runner",
            Self::Notes => "Notes",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Repair,
    Verify,
    Previous,
    Next,
    Review,
    RunReadAlong,
    RunClipTranscripts,
    SoundsRight,
    Heard,
    HeardSave,
    HeardCancel,
    UndoVerdict,
    Fullscreen,
}

/// Height of the picture block. With no persisted drag it follows the pane width;
/// a custom height remains bounded so at least 120 px of details stays reachable.
/// Room left under the picture for the turn card, which scrolls.
const CARD_RESERVE: f32 = 60.0;

pub fn picture_slot_height(width: f32, body_height: f32, custom: Option<f32>) -> f32 {
    let max_height = (body_height - CARD_RESERVE).max(120.0);
    // The picture is 16:9 with a toolbar row above it; taller than that is dead space.
    let natural = width * 9.0 / 16.0 + 76.0;
    let default_height = natural
        .min(max_height)
        .min((body_height - 200.0).max(120.0));
    custom
        .map(|height| height.min(natural))
        .unwrap_or(default_height)
        .clamp(120.0, max_height)
}

fn verification_label(
    turn: &crate::episode::Turn,
    edited: bool,
    regenerated: bool,
) -> (&'static str, egui::Color32) {
    match turn.human_verdict.as_ref().map(|item| item.verdict) {
        Some(crate::human_verdicts::Verdict::SoundsRight) => ("✓ you", t::status_passed()),
        Some(crate::human_verdicts::Verdict::AudioWrong) => {
            ("confirmed by you", t::status_failed())
        }
        _ => view::turn_verification(turn.verification, edited, regenerated),
    }
}

/// The inspector's text field: TRANSCRIPT only when this turn has a
/// `stress.json` entry with real expected text; anything else is FIRST WORDS
/// from `TURN_INDEX.csv` and is never labelled a transcript.
#[cfg(test)]
pub fn transcript_field(turn: &crate::episode::Turn) -> (&'static str, &str) {
    let expected = turn
        .verify
        .as_ref()
        .map(|v| v.expected.trim())
        .unwrap_or("");
    if expected.is_empty() {
        ("First words", turn.first_words.trim())
    } else {
        ("Transcript", expected)
    }
}

/// The turn's words under the picture. Highlighting follows playback.
/// `Run…` starts timings when this turn does not have them yet.
pub fn read_along_strip(
    ui: &mut Ui,
    episode: &Episode,
    turn_idx: usize,
    text: &str,
    position: Option<Duration>,
    enabled: bool,
) -> Option<Action> {
    let turn = &episode.turns[turn_idx];
    let is_clip = script::clip_id(text).is_some();
    let display = if is_clip {
        script::display_body(text)
    } else {
        text.to_owned()
    };
    let mut action = None;
    if is_clip {
        if let Some(clip) = episode.clip_transcripts.get(&turn.id) {
            let words = clip.as_words();
            let active = position.and_then(|position| {
                let ms = crate::word_timings::manifest_position(
                    &episode.manifest.turns[turn_idx],
                    position.as_millis() as u64,
                );
                read_along::active_range(&display, &words, ms)
            });
            paint_read_along(ui, &display, active);
        } else if let Some(prompt) = clip_transcript_prompt(episode, &turn.id) {
            ui.label(t::text(prompt, t::SECONDARY, t::text_muted()));
            if t::secondary_button(ui, "Run…", None, enabled).clicked() {
                action = Some(Action::RunClipTranscripts);
            }
        }
    } else if episode.read_along.words(&turn.id).is_some() {
        let words = episode.read_along.words(&turn.id).unwrap();
        let active = position.and_then(|position| {
            let ms = crate::word_timings::manifest_position(
                &episode.manifest.turns[turn_idx],
                position.as_millis() as u64,
            );
            read_along::active_range(&display, words, ms)
        });
        paint_read_along(ui, &display, active);
    } else if let Some(prompt) = read_along_prompt(episode, &turn.id) {
        ui.label(t::text(prompt, t::SECONDARY, t::text_muted()));
        if t::secondary_button(ui, "Run…", None, enabled).clicked() {
            action = Some(Action::RunReadAlong);
        }
    } else if let Some(notice) = &episode.read_along.notice {
        ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
    }
    action
}

fn paint_read_along(ui: &mut Ui, text: &str, active: Option<std::ops::Range<usize>>) {
    egui::ScrollArea::vertical()
        .id_salt("stage_read_along")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let width = ui.available_width();
            let measured = read_along::Transcript::measure_simple(ui, text, width, active);
            let (rect, _) = ui.allocate_exact_size(vec2(width, measured.height()), Sense::hover());
            if let Some(top) = measured.active_top() {
                ui.scroll_to_rect(
                    Rect::from_min_size(pos2(rect.left(), rect.top() + top), vec2(width, 24.0)),
                    Some(Align::Center),
                );
            }
            measured.paint(ui, rect);
        });
}

fn read_along_prompt(episode: &Episode, turn_id: &str) -> Option<&'static str> {
    if episode.read_along.words(turn_id).is_some() {
        return None;
    }
    let stale = episode
        .read_along
        .notice
        .as_deref()
        .is_some_and(|n| n.contains("out of date"));
    Some(if stale {
        "Read-along timings are out of date (episode re-rendered). Run Jobs → Read-along timings."
    } else {
        "No read-along timings yet. Run Jobs → Read-along timings."
    })
}

fn clip_transcript_prompt(episode: &Episode, turn_id: &str) -> Option<&'static str> {
    if episode.clip_transcripts.get(turn_id).is_some() {
        return None;
    }
    let stale = episode
        .clip_transcripts
        .notice
        .as_deref()
        .is_some_and(|n| n.contains("out of date"));
    Some(if stale {
        "Clip transcripts are out of date (episode re-rendered). Run Jobs → Clip transcripts."
    } else {
        "No ensemble transcript yet. Run Jobs → Clip transcripts."
    })
}

#[cfg(test)]
pub fn strip_clip_tag_for_display(body: &str) -> String {
    script::display_body(body)
}

#[expect(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    _mode: InspectorMode,
    episode: &Episode,
    turn_idx: usize,
    transport: Transport,
    position: Duration,
    auto_advance: bool,
    _can_previous: bool,
    _can_next: bool,
    file_field: &str,
    note_summary: &str,
    editing: &mut Editing,
    edit_mode: EditMode,
    edited: bool,
    regenerated: bool,
    enabled: bool,
    read_along: bool,
    picture: Option<&crate::picture::Frame>,
    picture_notice: Option<&str>,
    picture_youtube: &mut bool,
    picture_tex: &mut Option<(
        std::path::PathBuf,
        std::time::SystemTime,
        egui::TextureHandle,
    )>,
    picture_motion: Option<&egui::TextureHandle>,
    picture_preview: &mut crate::picture::Preview,
    human_heard: Option<&mut crate::human_verdicts::Draft>,
    picture_height: &mut Option<f32>,
) -> (Option<Action>, Option<editing::Action>) {
    let turn = &episode.turns[turn_idx];
    let speaker = &episode.speakers[turn.speaker_idx];
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [rect.left_top(), rect.left_bottom()],
        egui::Stroke::new(t::BORDER, t::border_default()),
    );
    let body = rect;
    let mut body_ui = ui.new_child(
        UiBuilder::new()
            .id_salt("inspector_body")
            .max_rect(view::inset(body, t::SPACE_16, 0.0))
            .layout(Layout::top_down(Align::Min)),
    );
    body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
    let mut action = None;
    let mut edit_action = None;
    let scope = match (&editing.changes, &editing.turns) {
        (Some(changes), Some(turns)) => {
            Some(script::RenderScope::from_changes(changes, &turns.turns))
        }
        _ => None,
    };
    // Keep the picture above the independently scrollable turn details. Reserve
    // room for the card even when the available picture is very wide.
    if let Some(frame) = picture {
        body_ui.add_space(t::SPACE_8);
        let max_height = (body.height() - CARD_RESERVE).max(120.0);
        let slot_height =
            picture_slot_height(body_ui.available_width(), body.height(), *picture_height);
        body_ui.allocate_ui_with_layout(
            vec2(body_ui.available_width(), slot_height),
            Layout::top_down(Align::Min),
            |ui| {
                if crate::picture::show(
                    ui,
                    frame,
                    picture_youtube,
                    picture_tex,
                    picture_motion,
                    None,
                    picture_preview,
                ) {
                    action = Some(Action::Fullscreen);
                }
            },
        );
        let splitter = view::splitter_horizontal(
            ui,
            "picture_splitter",
            body_ui.min_rect().bottom(),
            body.left(),
            body.right(),
        );
        if splitter.reset {
            *picture_height = None;
        } else if splitter.drag_delta != 0.0 {
            *picture_height = Some((slot_height + splitter.drag_delta).clamp(120.0, max_height));
        }
    }
    egui::ScrollArea::vertical()
        .id_salt("inspector_scroll")
        .auto_shrink([false, false])
        .show(&mut body_ui, |ui| {
            ui.add_space(t::SPACE_16);
            ui.spacing_mut().item_spacing.y = t::SPACE_12;
            if let Some(notice) = picture_notice {
                ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
            }
            if edit_mode == EditMode::Panel && editing.k.new_turn.is_some() {
                crate::phase_k::new_editor(ui, editing, true);
                return;
            }
            egui::Frame::new()
                .fill(t::bg_surface())
                .stroke(egui::Stroke::new(1.0, t::border_default()))
                .corner_radius(t::RADIUS_CONTROL)
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.set_min_width((ui.available_width()).max(0.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(t::heading(format!("Turn {}", turn.index), t::BODY));
                        ui.label(t::text(
                            format!(
                                "{} → {} · {:.2}s",
                                view::time(turn.start_ms),
                                view::time(turn.end_ms),
                                turn.end_ms.saturating_sub(turn.start_ms) as f64 / 1000.0
                            ),
                            t::CAPTION,
                            t::text_muted(),
                        ));
                        let (label, colour) = verification_label(turn, edited, regenerated);
                        ui.label(t::text(label, t::CAPTION, colour));
                    });
                    ui.horizontal_wrapped(|ui| {
                        if t::primary_button(ui, "Regenerate", None, enabled && !editing.busy())
                            .clicked()
                        {
                            editing.k.action =
                                Some(crate::phase_k::MenuAction::Regenerate(turn_idx));
                        }
                        if t::secondary_button(ui, "Repair", None, enabled).clicked() {
                            action = Some(Action::Repair);
                        }
                        if t::secondary_button(ui, "Verify", None, enabled)
                            .on_hover_text("Verify the episode (existing verification job)")
                            .clicked()
                        {
                            action = Some(Action::Verify);
                        }
                        if t::secondary_button(ui, "Edit E", None, enabled).clicked() {
                            edit_action = Some(editing::Action::Open);
                        }
                    });
                    if turn.verification == crate::episode::VerificationState::Failed
                        || turn.human_verdict.is_some()
                    {
                        ui.horizontal_wrapped(|ui| {
                            if turn.human_verdict.is_some() {
                                if t::secondary_button(ui, "Undo", None, enabled).clicked() {
                                    action = Some(Action::UndoVerdict);
                                }
                            } else {
                                if t::secondary_button(ui, "Sounds right G", None, enabled)
                                    .clicked()
                                {
                                    action = Some(Action::SoundsRight);
                                }
                                if t::secondary_button(ui, "I heard… H", None, enabled).clicked()
                                {
                                    action = Some(Action::Heard);
                                }
                            }
                        });
                    }
                    if let Some(draft) = human_heard {
                        match crate::table::heard_field(ui, "inspector_human_heard", draft) {
                            Some(true) => action = Some(Action::HeardSave),
                            Some(false) => action = Some(Action::HeardCancel),
                            None => {}
                        }
                    }
                    if let Some(heard) = turn
                        .human_verdict
                        .as_ref()
                        .and_then(|verdict| verdict.human_heard.as_deref())
                    {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(t::text("You heard", t::CAPTION, t::text_subtle()));
                            ui.label(t::text(heard, t::CAPTION, t::status_failed()));
                        });
                    }
                    let chips = crate::table::script_chips(
                        editing.body(turn_idx).unwrap_or(&turn.first_words),
                    );
                    for (label, value) in [
                        ("Source", chips.book_full.as_deref().unwrap_or("—")),
                        ("Shot", chips.shot_full.as_deref().unwrap_or("—")),
                        (
                            "Verify",
                            if edited {
                                "Not verified since the last edit"
                            } else {
                                verification_label(turn, false, regenerated).0
                            },
                        ),
                        (
                            "Note",
                            if note_summary.is_empty() {
                                "—"
                            } else {
                                note_summary
                            },
                        ),
                    ] {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(t::text(label, t::CAPTION, t::text_subtle()));
                            ui.label(t::text(
                                value,
                                t::CAPTION,
                                if label == "Note" {
                                    t::note()
                                } else {
                                    t::text_muted()
                                },
                            ));
                        });
                    }
                });
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        !editing.edit_tab,
                        t::text("Turn view", t::BODY, t::text_primary()),
                    )
                    .clicked()
                {
                    editing.edit_tab = false;
                }
                if ui
                    .selectable_label(
                        editing.edit_tab,
                        t::text("Edit", t::BODY, t::text_primary()),
                    )
                    .clicked()
                {
                    edit_action = Some(editing::Action::Open);
                }
            });
            // Speaker + verification row.

            ui.horizontal(|ui| {
                let colour = t::speaker_colour(speaker.colour_idx);
                let (bar, _) =
                    ui.allocate_exact_size(vec2(t::SPACE_2, t::SPACE_12), Sense::hover());
                ui.painter().rect_filled(bar, 0, colour);
                ui.label(
                    egui::RichText::new(&speaker.name)
                        .font(t::font(t::SPEAKER_LABEL))
                        .color(colour),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (label, colour) = verification_label(turn, edited, regenerated);
                    ui.label(t::text(label, t::SECONDARY, colour));
                });
            });
            if edited && transport.turn() == Some(turn_idx) {
                ui.label(t::text(
                    "Audio is from before this edit",
                    t::SECONDARY,
                    t::accent(),
                ));
            }
            let raw_body = editing.body(turn_idx).map(str::to_owned);
            let is_clip = raw_body
                .as_deref()
                .is_some_and(|b| script::clip_id(b).is_some());
            let clip_turn = is_clip
                .then(|| episode.clip_transcripts.get(&turn.id))
                .flatten();
            let ensemble_text = clip_turn.map(ClipTurn::ensemble_text);
            if editing.edit_tab && edit_mode == EditMode::Panel && editing.draft.is_some() {
                let height = editing::field_height(
                    ui,
                    &editing.draft.as_ref().unwrap().text,
                    ui.available_width(),
                    body.height() - t::EDITOR_CHROME_HEIGHT,
                );
                edit_action = editing::editor(
                    ui,
                    editing,
                    height,
                    false,
                    enabled,
                    ensemble_text.as_deref(),
                )
                .or(edit_action);
            } else if let Some(body_text) = &raw_body {
                // Badge already shows the clip id; strip the raw tag here.
                let display = if is_clip {
                    script::display_body(body_text)
                } else {
                    body_text.clone()
                };
                field(ui, "Transcript", &display, false);
            } else {
                // The legacy verification-text helper remains available to verification views.
                field(ui, "First words", &turn.first_words, false);
                ui.label(t::text(
                    format!("Full text unavailable: {}", editing.unavailable()),
                    t::SECONDARY,
                    t::text_muted(),
                ));
            }
            if let Some(error) = &editing.changes_error {
                ui.label(t::text(
                    format!("Edit markers unavailable: {error}"),
                    t::CAPTION,
                    t::status_failed(),
                ));
            }
            if is_clip && !editing.edit_tab {
                if let Some(clip) = clip_turn {
                    let script_text = raw_body
                        .as_deref()
                        .map(script::display_body)
                        .unwrap_or_default();
                    let ensemble = ensemble_text.as_deref().unwrap_or("");
                    let words = clip.as_words();
                    let row_maps = read_along::word_mapping(&script_text, &words).is_some();
                    let play_ms = matches!(transport, Transport::Playing(_)).then(|| {
                        crate::word_timings::manifest_position(
                            &episode.manifest.turns[turn_idx],
                            position.as_millis() as u64,
                        )
                    });
                    let active = play_ms.and_then(|ms| {
                        if row_maps {
                            None
                        } else {
                            read_along::active_range(ensemble, &words, ms)
                        }
                    });
                    ensemble_block(
                        ui,
                        clip,
                        ensemble,
                        active,
                        !row_maps,
                        clip.has_script_words(),
                    );
                } else if read_along && let Some(prompt) = clip_transcript_prompt(episode, &turn.id)
                {
                    ui.label(t::text(prompt, t::SECONDARY, t::text_muted()));
                    if t::secondary_button(ui, "Run…", None, enabled).clicked() {
                        action = Some(Action::RunClipTranscripts);
                    }
                } else if let Some(notice) = &episode.clip_transcripts.notice {
                    ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
                }
            } else if !is_clip
                && read_along
                && !editing.edit_tab
                && let Some(prompt) = read_along_prompt(episode, &turn.id)
            {
                ui.label(t::text(prompt, t::SECONDARY, t::text_muted()));
                if t::secondary_button(ui, "Run…", None, enabled).clicked() {
                    action = Some(Action::RunReadAlong);
                }
            } else if !is_clip
                && let Some(notice) = &episode.read_along.notice
                && !read_along
            {
                ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
            }
            if let Some(notice) = &editing.notice {
                ui.label(t::text(notice, t::SECONDARY, t::text_muted()));
            }
            if let Some(report) = &editing.k.authority {
                for problem in report.problems.iter().filter(|p| p.index == turn_idx) {
                    ui.label(t::text(
                        format!("{} {}", problem.tag, problem.message),
                        t::CAPTION,
                        t::status_failed(),
                    ));
                }
            }
            if editing.edit_tab && editing.has_edits() {
                let can_render = scope.as_ref().is_some_and(|s| s.synthesis_enabled());
                let response = t::secondary_button(
                    ui,
                    "Re-render edited turns",
                    None,
                    enabled && !editing.busy() && can_render,
                );
                let response = if !can_render {
                    response.on_hover_text(
                        "Only audio-clip transcript corrections changed; nothing to synthesize.",
                    )
                } else {
                    response
                };
                if response.clicked() {
                    edit_action = Some(editing::Action::Render);
                }
            }
            if editing.edit_tab && edit_mode == EditMode::Panel {
                if edited
                    && t::secondary_button(ui, "Regenerate", None, enabled && !editing.busy())
                        .clicked()
                {
                    edit_action = Some(editing::Action::Regenerate);
                }
                return;
            }

            field(
                ui,
                "Audio",
                &format!(
                    "{} → {} · {:.3} seconds",
                    view::time(turn.start_ms),
                    view::time(turn.end_ms),
                    (turn.end_ms - turn.start_ms) as f64 / 1000.0
                ),
                true,
            );
            field(ui, "File", file_field, true);
            ui.label(t::text(
                status_sentence(turn.index, transport, position, auto_advance),
                t::BODY,
                t::accent(),
            ));
            if ui.button("Review verification").clicked() {
                action = Some(Action::Review);
            }
            ui.add_space(t::SPACE_16);
        });
    (action, edit_action)
}

fn ensemble_block(
    ui: &mut Ui,
    clip: &ClipTurn,
    ensemble: &str,
    active: Option<std::ops::Range<usize>>,
    follow_recording: bool,
    has_script_words: bool,
) {
    // Status lines first so disagreement / follow-recording stay above the fold
    // when the merged text is long.
    ui.spacing_mut().item_spacing.y = t::SPACE_5;
    t::field_label(ui, "Ensemble transcript");
    ui.spacing_mut().item_spacing.y = t::SPACE_8;
    if has_script_words {
        ui.label(t::text(
            "Row highlighting is aligned to your transcript; unmatched words are approximate.",
            t::CAPTION,
            t::text_muted(),
        ));
    } else if follow_recording {
        ui.label(t::text(
            "Highlighting follows the recording's transcript",
            t::CAPTION,
            t::text_muted(),
        ));
    }
    if clip.listen_manually {
        ui.label(t::text(
            format!(
                "Listen manually: engines disagree by {:.1}%",
                clip.whisper_disagreement_pct
            ),
            t::SECONDARY,
            t::status_failed(),
        ));
    } else {
        ui.label(t::text(
            format!("Whisper disagreement {:.1}%", clip.whisper_disagreement_pct),
            t::CAPTION,
            t::text_muted(),
        ));
    }
    if !clip.all_phonon2() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t::SPACE_8;
            for engine in clip.engine_labels() {
                ui.label(t::text(engine, t::CAPTION, t::text_muted()));
            }
        });
    }
    for warning in &clip.coverage_warnings {
        let excerpt = warning.excerpt.trim();
        if !excerpt.is_empty() {
            ui.label(t::text(
                format!("Coverage warning: {excerpt}"),
                t::CAPTION,
                t::status_failed(),
            ));
        }
    }
    let width = ui.available_width();
    let measured = read_along::Transcript::measure_simple(ui, ensemble, width, active);
    let height = measured.galley.size().y + t::SPACE_4 * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    measured.paint(ui, rect);
    ui.spacing_mut().item_spacing.y = t::SPACE_12;
}

/// One labelled detail field: 10/600 uppercase muted label over the value.
/// The gap after the label is SPACE_5 (egui applies the spacing in effect when
/// the widget is added); between fields it is SPACE_12.
fn field(ui: &mut Ui, label: &str, value: &str, mono: bool) {
    ui.spacing_mut().item_spacing.y = t::SPACE_5;
    t::field_label(ui, label);
    ui.spacing_mut().item_spacing.y = t::SPACE_12;
    let rich = if mono {
        egui::RichText::new(value)
            .font(t::mono(t::BODY))
            .color(t::text_primary())
    } else {
        t::text(value, t::BODY, t::text_primary())
    };
    ui.label(rich);
}

fn status_sentence(
    turn_index: usize,
    transport: Transport,
    _position: Duration,
    _auto_advance: bool,
) -> String {
    let local = "Transcript edits are local until saved; rendered audio remains unchanged.";
    match transport {
        Transport::Playing(_) => format!("Listening to turn {turn_index:03}. {local}"),
        Transport::Paused(_) => format!("Paused on turn {turn_index:03}. {local}"),
        Transport::Idle => {
            format!("Turn {turn_index:03} selected. Space plays it; ↑ ↓ move the selection.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_display_strips_clip_tag() {
        assert_eq!(
            strip_clip_tag_for_display("[clip:atwater_1981] Spoken words."),
            "Spoken words."
        );
        assert_eq!(strip_clip_tag_for_display("plain text"), "plain text");
    }
}
