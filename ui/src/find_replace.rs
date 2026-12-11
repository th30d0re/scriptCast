//! Find/replace controls and their UI lifecycle, kept separate from the browser shell.
use crate::{Browser, editing, view};
use crate::{
    find::{self, Matcher, Mode, Occurrence, Plan},
    theme as t,
};
use eframe::egui::{self, Ui};

#[derive(Default)]
pub struct FindReplace {
    pub expanded: bool,
    pub matches: Vec<Occurrence>,
    pub current: Option<usize>,
    pub invalid: bool,
    pub replace_open: bool,
    pub replacement: String,
    pub confirmation: Option<(Plan, String)>,
    pub saved_counts: Option<(usize, usize)>,
    pub capture_query: Option<String>,
}

pub fn field_id() -> egui::Id {
    egui::Id::new("turn_search")
}

impl Browser {
    pub(crate) fn find_visibility(&self) -> Vec<bool> {
        let Some(episode) = &self.episode else {
            return vec![];
        };
        let options = &self.preferences.find;
        let matcher = Matcher::new(&self.filters.search, options);
        episode
            .turns
            .iter()
            .enumerate()
            .map(|(row, turn)| {
                let body = self.editing.body(row).unwrap_or(&turn.first_words);
                self.filters.speaker.is_none_or(|s| s == turn.speaker_idx)
                    && (!self.filters.failed_only || turn.verification == crate::V::Failed)
                    && (options.mode == Mode::Words
                        || ((options.include_clips || crate::script::clip_id(body).is_none())
                            && matcher.as_ref().is_ok_and(|m| {
                                m.matches_turn(
                                    &crate::script::display_body(body),
                                    &episode.speakers[turn.speaker_idx].name,
                                    turn.index,
                                )
                            })))
            })
            .collect()
    }

    pub(crate) fn refresh_find(&mut self) {
        if self.pending.is_none()
            && let Some(query) = self.find.capture_query.take()
        {
            self.filters.search = query;
        }
        let options = &self.preferences.find;
        let matcher = Matcher::new(&self.filters.search, options);
        self.find.invalid = matcher.is_err();
        let mut matches = Vec::new();
        if let (Ok(matcher), Some(episode)) = (matcher, &self.episode)
            && !self.filters.search.is_empty()
        {
            let visible = self.find_visibility();
            for (row, turn) in episode.turns.iter().enumerate() {
                if !visible[row] {
                    continue;
                }
                let body = self.editing.body(row).unwrap_or(&turn.first_words);
                if !options.include_clips && crate::script::clip_id(body).is_some() {
                    continue;
                }
                let mut found = find::occurrences(row, body, &matcher, options);
                if options.mode == Mode::Turns {
                    found.truncate(1);
                    if found.is_empty() {
                        found.push(Occurrence {
                            row,
                            displayed: 0..0,
                            body: None,
                        });
                    }
                }
                matches.extend(found);
            }
        }
        if matches != self.find.matches {
            let old = self.find.current.and_then(|i| self.find.matches.get(i));
            let current = old
                .and_then(|m| matches.iter().position(|n| m == n))
                .or_else(|| (!matches.is_empty()).then_some(0));
            self.find.matches = matches;
            self.find.current = current;
            self.select_find_match();
        }
    }

    fn select_find_match(&mut self) {
        if let Some(row) = self
            .find
            .current
            .and_then(|i| self.find.matches.get(i))
            .map(|m| m.row)
        {
            self.select(row);
            if self.selected == Some(row) {
                self.scroll_to = Some(row);
            }
        }
    }

    pub(crate) fn step_find(&mut self, previous: bool) {
        self.refresh_find();
        self.find.current = find::navigate(self.find.current, self.find.matches.len(), previous);
        self.select_find_match();
    }

    fn replace_plan(&self, current: bool) -> Plan {
        let Some(turns) = &self.editing.turns else {
            return Plan::default();
        };
        let Ok(matcher) = Matcher::new(&self.filters.search, &self.preferences.find) else {
            return Plan::default();
        };
        let selected = if current {
            let Some(found) = self.find.current.and_then(|i| self.find.matches.get(i)) else {
                return Plan::default();
            };
            Some(found)
        } else {
            None
        };
        let visible = self.find_visibility();
        let turns: Vec<_> = turns
            .turns
            .iter()
            .filter(|turn| visible.get(turn.index).copied().unwrap_or(false))
            .cloned()
            .collect();
        find::plan(
            &turns,
            &matcher,
            &self.preferences.find,
            &self.find.replacement,
            selected,
        )
    }

    pub(crate) fn filter_height(&self) -> f32 {
        t::FILTER_COMPACT_HEIGHT
            + if self.find.expanded || self.focus_search || self.find.replace_open {
                100.0
            } else {
                0.0
            }
            + if self.find.replace_open { 100.0 } else { 0.0 }
    }

    pub(crate) fn filter_bar(&mut self, ui: &mut Ui) {
        if self.episode.is_none() {
            return;
        }
        self.refresh_find();
        if self.focus_search || self.find.replace_open {
            self.find.expanded = true;
        }
        let rect = view::inset(ui.max_rect(), t::SPACE_12, t::SPACE_4);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        ui.spacing_mut().item_spacing = egui::vec2(t::SPACE_4, t::SPACE_4);
        let top = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 26.0));
        let find_rect = egui::Rect::from_min_max(
            egui::pos2((top.right() - 110.0).max(top.left()), top.top()),
            top.max,
        );
        let mut find_ui = ui.new_child(egui::UiBuilder::new().max_rect(find_rect));
        find_ui.horizontal(|ui| {
            let hint = t::find_shortcut(ui, false);
            let button = ui.interact(hint.rect, ui.id().with("find_toggle"), egui::Sense::click());
            button
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Find"));
            if button.clicked() {
                self.find.expanded = !self.find.expanded;
                self.focus_search = self.find.expanded;
            }
        });
        let chips_rect =
            egui::Rect::from_min_max(top.min, egui::pos2(find_rect.left() - 4.0, top.bottom()));
        let mut chips_ui = ui.new_child(egui::UiBuilder::new().max_rect(chips_rect));
        egui::ScrollArea::horizontal()
            .id_salt("filter_chips")
            .show(&mut chips_ui, |ui| {
                ui.horizontal(|ui| {
                    let e = self.episode.as_ref().unwrap();
                    for (idx, speaker) in e.speakers.iter().enumerate() {
                        let count = e
                            .turns
                            .iter()
                            .filter(|turn| turn.speaker_idx == idx)
                            .count();
                        let initials: String = speaker
                            .name
                            .split_whitespace()
                            .filter_map(|s| s.chars().next())
                            .take(2)
                            .collect();
                        if ui
                            .selectable_label(
                                self.filters.speaker == Some(idx),
                                t::text(
                                    format!("{initials} {count}"),
                                    t::CAPTION,
                                    t::speaker_colour(speaker.colour_idx),
                                ),
                            )
                            .on_hover_text(&speaker.name)
                            .clicked()
                        {
                            self.filters.speaker = if self.filters.speaker == Some(idx) {
                                None
                            } else {
                                Some(idx)
                            };
                        }
                    }
                    ui.toggle_value(
                        &mut self.filters.failed_only,
                        format!("Failed {}", e.count(crate::V::Failed)),
                    );
                    let stale = self.editing.markers(e.turns.len()).unwrap_or_default();
                    if !stale.is_empty()
                        && ui
                            .add_enabled(
                                !self.jobs.busy() && !self.editing.busy(),
                                egui::Button::new(t::text(
                                    format!("Edited {} · Regenerate", stale.len()),
                                    t::CAPTION,
                                    t::status_warning(),
                                )),
                            )
                            .clicked()
                    {
                        self.request_regenerate_edited(stale, ui.ctx());
                    }
                });
            });
        ui.allocate_rect(top, egui::Sense::hover());
        if self.find.expanded {
            ui.horizontal_wrapped(|ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.filters.search)
                        .id(field_id())
                        .font(t::font(t::BODY))
                        .hint_text("Find words")
                        .desired_width(140.0),
                );
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
                if response.changed() {
                    self.refresh_find();
                }
                let count = if self.find.invalid {
                    "Invalid pattern".into()
                } else {
                    format!(
                        "{} / {}",
                        self.find.current.map_or(0, |i| i + 1),
                        self.find.matches.len()
                    )
                };
                ui.label(t::text(count, t::CAPTION, t::text_muted()));
                for (label, previous) in [("Previous", true), ("Next", false)] {
                    if ui
                        .add_enabled(!self.find.matches.is_empty(), egui::Button::new(label))
                        .clicked()
                    {
                        self.step_find(previous);
                    }
                }
                ui.menu_button("Options", |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.preferences.find.mode, Mode::Words, "Words");
                        ui.selectable_value(&mut self.preferences.find.mode, Mode::Turns, "Turns");
                    });
                    ui.checkbox(&mut self.preferences.find.match_case, "Match case");
                    ui.checkbox(&mut self.preferences.find.whole_word, "Whole word");
                    ui.checkbox(
                        &mut self.preferences.find.regular_expression,
                        "Regular expression",
                    );
                    ui.checkbox(
                        &mut self.preferences.find.include_clips,
                        "Include audio clips",
                    );
                    editing::mode_toggle(ui, &mut self.preferences.edit_mode);
                    ui.checkbox(
                        &mut self.preferences.inspector_hidden,
                        "Hide selected-turn column",
                    );
                });
                if t::find_shortcut(ui, true).clicked() {
                    self.find.replace_open = !self.find.replace_open;
                }
                if ui.button("Close").clicked() {
                    self.find.expanded = false;
                    self.find.replace_open = false;
                }
            });
        }
        if self.find.replace_open {
            ui.horizontal_wrapped(|ui| {
                ui.label("Replace");
                ui.add(
                    egui::TextEdit::singleline(&mut self.find.replacement)
                        .desired_width(140.0)
                        .font(t::font(t::BODY)),
                );
                let ready = !self.find.invalid
                    && !self.editing.loading()
                    && !self.editing.busy()
                    && !self.jobs.busy()
                    && self.pending.is_none();
                let current = self.replace_plan(true);
                let all = self.replace_plan(false);
                if ui
                    .add_enabled(
                        ready && current.occurrences > 0,
                        egui::Button::new("Replace"),
                    )
                    .clicked()
                {
                    self.save_replacements(current, ui.ctx());
                }
                if ui
                    .add_enabled(
                        ready && all.occurrences > 0,
                        egui::Button::new("Replace all"),
                    )
                    .clicked()
                {
                    if self.editing.draft.is_some() {
                        self.editing.notice = Some("Save or cancel the open edit first".into());
                    } else if let Some(hash) = self.editing.loaded_sha256.clone() {
                        self.find.confirmation = Some((all.clone(), hash));
                    }
                }
                ui.label(t::text(all.preview(), t::CAPTION, t::text_muted()));
            });
        }
        self.refresh_find();
    }

    pub(crate) fn replace_dialog(&mut self, ctx: &egui::Context) {
        let Some((plan, hash)) = self.find.confirmation.clone() else {
            return;
        };
        let name = self
            .editing
            .turns
            .as_ref()
            .and_then(|s| s.script_path.file_name())
            .unwrap_or_default()
            .to_string_lossy();
        let mut confirm = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::new("replace_confirmation"))
            .backdrop_color(t::bg_scrim())
            .frame(
                egui::Frame::new()
                    .fill(t::bg_raised())
                    .stroke(egui::Stroke::new(t::BORDER, t::border_default()))
                    .corner_radius(t::RADIUS_DIALOG as u8)
                    .inner_margin(t::DIALOG_PADDING),
            )
            .show(ctx, |ui| {
                ui.set_width(t::DIALOG_WIDTH - t::DIALOG_PADDING * 2.0);
                ui.spacing_mut().item_spacing.y = t::SPACE_12;
                ui.label(t::heading(
                    format!(
                        "Replace {} occurrences in {} turns of {name}?",
                        plan.occurrences,
                        plan.edits.len()
                    ),
                    t::DIALOG_TITLE,
                ));
                ui.label("A checkpoint of the script is saved first; rendered audio is unchanged.");
                egui::ScrollArea::vertical()
                    .max_height(t::EDITOR_MAX_HEIGHT)
                    .show(ui, |ui| {
                        for (turn, after) in plan.edits.iter().take(10) {
                            ui.label(format!(
                                "Turn {:03}: {} → {}",
                                turn.index,
                                snippet(&turn.body, after).0,
                                snippet(&turn.body, after).1
                            ));
                        }
                        if plan.edits.len() > 10 {
                            ui.label(format!("+{} more", plan.edits.len() - 10));
                        }
                    });
                ui.horizontal(|ui| {
                    confirm = t::primary_button(ui, "Replace all", None, true).clicked();
                    cancel = t::secondary_button(ui, "Cancel", None, true).clicked();
                });
            });
        if cancel || response.should_close() {
            self.find.confirmation = None;
        }
        if confirm {
            self.find.confirmation = None;
            if self.editing.loaded_sha256.as_deref() != Some(&hash) {
                self.editing.notice = Some("The script changed. Review replacements again.".into());
            } else {
                self.save_replacements(plan, ctx);
            }
        }
    }
}

fn snippet(before: &str, after: &str) -> (String, String) {
    let prefix = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let start = prefix.saturating_sub(30);
    let compact = |text: &str| {
        let piece: String = text.chars().skip(start).take(100).collect();
        format!(
            "{}{}{}",
            if start > 0 { "…" } else { "" },
            piece.replace(['\r', '\n'], " "),
            if text.chars().count() > start + 100 {
                "…"
            } else {
                ""
            }
        )
    };
    (compact(before), compact(after))
}

impl Browser {
    pub(crate) fn find_shortcuts(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|m| m.has_focus(field_id()));
        let (replace, find, previous, next, escape) = ctx.input_mut(|i| {
            let replace = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::ALT,
                egui::Key::F,
            );
            let find = i.consume_key(egui::Modifiers::COMMAND, egui::Key::F);
            let previous = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::G,
            ) || (focused
                && i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter));
            let next = i.consume_key(egui::Modifiers::COMMAND, egui::Key::G)
                || (focused && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
            let escape = focused && i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            (replace, find, previous, next, escape)
        });
        if replace {
            self.find.replace_open = true;
        }
        if find || replace {
            self.focus_search = true;
            self.jobs.mode = Some(crate::inspector::InspectorMode::SelectedTurn);
        }
        if previous || next {
            self.step_find(previous);
        }
        if escape {
            if self.filters.search.is_empty() {
                ctx.memory_mut(|m| m.surrender_focus(field_id()));
            } else {
                self.filters.search.clear();
                self.refresh_find();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        episode::Episode,
        script::{ScriptTurn, ScriptTurns},
    };
    use std::path::PathBuf;

    fn app() -> Browser {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/episode_small");
        let mut app = Browser {
            episode: Some(Episode::load(&path).unwrap()),
            ..Default::default()
        };
        app.editing.manifest_len = Some(3);
        app.editing.turns = Some(ScriptTurns {
            script_path: path.join("script.md"),
            script_sha256: "test-hash".into(),
            line_ending: "lf".into(),
            turns: [
                "A full transcript with café café",
                "Nothing",
                "[clip:café] café",
            ]
            .iter()
            .enumerate()
            .map(|(index, body)| ScriptTurn {
                index,
                turn_id: format!("{index}"),
                speaker_id: "s".into(),
                display_name: "S".into(),
                header_line: 1,
                body_start: 2,
                body_end: 2,
                body: (*body).into(),
            })
            .collect(),
        });
        app
    }

    #[test]
    fn words_search_full_bodies_keeps_rows_and_turns_mode_filters() {
        let mut app = app();
        app.filters.search = "café".into();
        app.refresh_find();
        assert_eq!(app.find.matches.len(), 3);
        assert_eq!(app.visible_indices(), vec![0, 1, 2]);
        assert_eq!(app.selected, Some(0));
        app.step_find(true);
        assert_eq!(app.selected, Some(2));
        assert_eq!(app.scroll_to, Some(2));
        app.step_find(false);
        assert_eq!(app.find.current, Some(0));
        app.preferences.find.mode = Mode::Turns;
        app.refresh_find();
        assert_eq!(app.visible_indices(), vec![0, 2]);
        assert_eq!(app.find.matches.len(), 2);
        app.step_find(true);
        assert_eq!(app.selected, Some(2));
        app.preferences.find.include_clips = false;
        app.refresh_find();
        assert_eq!(app.visible_indices(), vec![0]);
    }

    #[test]
    fn turns_mode_preserves_legacy_filters_with_fallback_text() {
        let mut app = app();
        app.editing.turns = None;
        app.preferences.find.mode = Mode::Turns;
        for query in ["", "WORLD", "alice", "000", "002", "nothing"] {
            for speaker in [None, Some(0), Some(1)] {
                for failed_only in [false, true] {
                    app.filters.search = query.into();
                    app.filters.speaker = speaker;
                    app.filters.failed_only = failed_only;
                    assert_eq!(
                        app.find_visibility(),
                        app.filters.matches(app.episode.as_ref().unwrap())
                    );
                }
            }
        }
    }

    #[test]
    fn replace_preview_scopes_turns_and_any_draft_blocks_save() {
        let mut app = app();
        app.filters.search = "café".into();
        app.find.replacement = "tea".into();
        app.refresh_find();
        let all = app.replace_plan(false);
        assert_eq!((all.occurrences, all.edits.len(), all.skipped), (3, 2, 1));
        assert_eq!(app.replace_plan(true).occurrences, 1);
        app.editing.open(0);
        app.save_replacements(all, &egui::Context::default());
        assert_eq!(
            app.editing.notice.as_deref(),
            Some("Save or cancel the open edit first")
        );
        assert!(!app.editing.busy());
    }

    fn key(
        app: &mut Browser,
        ctx: &egui::Context,
        key: egui::Key,
        modifiers: egui::Modifiers,
        id: egui::Id,
    ) {
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            },
            |_| {
                ctx.memory_mut(|m| m.request_focus(id));
                app.shortcuts(ctx);
            },
        );
        output.textures_delta.clear();
    }

    #[test]
    fn find_keyboard_navigation_escape_and_inline_suppression() {
        let mut app = app();
        let ctx = egui::Context::default();
        t::apply(&ctx);
        app.filters.search = "café".into();
        app.refresh_find();
        key(
            &mut app,
            &ctx,
            egui::Key::Enter,
            egui::Modifiers::NONE,
            field_id(),
        );
        assert_eq!(app.find.current, Some(1));
        key(
            &mut app,
            &ctx,
            egui::Key::Enter,
            egui::Modifiers::SHIFT,
            field_id(),
        );
        assert_eq!(app.find.current, Some(0));
        key(
            &mut app,
            &ctx,
            egui::Key::G,
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            field_id(),
        );
        assert_eq!(app.find.current, Some(2));
        key(
            &mut app,
            &ctx,
            egui::Key::F,
            egui::Modifiers::COMMAND | egui::Modifiers::ALT,
            field_id(),
        );
        assert!(app.find.replace_open);
        key(
            &mut app,
            &ctx,
            egui::Key::Escape,
            egui::Modifiers::NONE,
            field_id(),
        );
        assert!(app.filters.search.is_empty());
        assert!(ctx.memory(|m| m.has_focus(field_id())));
        key(
            &mut app,
            &ctx,
            egui::Key::Escape,
            egui::Modifiers::NONE,
            field_id(),
        );
        assert!(!ctx.memory(|m| m.has_focus(field_id())));
        app.preferences.edit_mode = editing::EditMode::Row;
        app.editing.open(0);
        app.find.replace_open = false;
        app.focus_search = false;
        key(
            &mut app,
            &ctx,
            egui::Key::F,
            egui::Modifiers::COMMAND | egui::Modifiers::ALT,
            editing::editor_id(),
        );
        assert!(!app.find.replace_open && !app.focus_search);
        key(
            &mut app,
            &ctx,
            egui::Key::Escape,
            egui::Modifiers::NONE,
            editing::editor_id(),
        );
        assert!(app.editing.draft.is_none());
    }
}
