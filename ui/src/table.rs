use crate::{
    editing::{self, EditMode, Editing},
    read_along, view,
};
use crate::{
    episode::{Episode, Turn, VerificationState as V},
    not_heard, script, theme as t,
};
use eframe::egui::{self, Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::ops::Range;

/// True when a turn's WAV is newer than `stress.json` (audio re-rendered since verify).
fn turn_stress_stale(episode: &Episode, turn: &Turn) -> bool {
    let Some(stress_time) = episode.stress_mtime else {
        return false;
    };
    turn.wav_paths.iter().any(|path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .is_some_and(|wav_time| wav_time > stress_time)
    })
}

/// Display-text byte ranges for words Whisper did not hear on a Failed turn.
fn not_heard_ranges(episode: &Episode, turn: &Turn, display: &str) -> Vec<(usize, usize)> {
    if turn.verification != V::Failed || turn_stress_stale(episode, turn) {
        return Vec::new();
    }
    let Some(verify) = turn.verify.as_ref() else {
        return Vec::new();
    };
    if verify.expected.trim().is_empty() {
        return Vec::new();
    }
    not_heard::not_heard_in_display(&verify.expected, &verify.heard, display)
}

fn not_heard_style(edit_mode: EditMode) -> read_along::NotHeardStyle {
    match edit_mode {
        EditMode::Row => read_along::NotHeardStyle::Inline,
        EditMode::Panel => read_along::NotHeardStyle::Pill,
    }
}

fn comment_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find("<!--") {
        let start = from + start;
        let after = start + 4;
        let Some(end_rel) = text[after..].find("-->") else {
            break;
        };
        let end = after + end_rel + 3;
        spans.push(start..end);
        from = end;
    }
    spans
}

/// Byte index where trailing HTML comments (and the whitespace between them) begin.
/// Earlier comments stay in the bubble so find, read-along, and not-heard offsets still match.
pub(crate) fn trailing_comment_start(text: &str) -> usize {
    let spans = comment_spans(text);
    let mut end = text.len();
    let mut cut = text.len();
    for span in spans.iter().rev() {
        let between = text.get(span.end..end).unwrap_or("");
        if between.chars().all(char::is_whitespace) {
            cut = span.start;
            end = span.start;
        } else {
            break;
        }
    }
    cut
}

/// Bubble text. Trailing comments are removed only as a suffix, so every kept byte
/// keeps its index. A find hit inside a trailing comment keeps the full body.
pub(crate) fn bubble_display(full: &str, matches: &[Range<usize>]) -> String {
    let cut = trailing_comment_start(full);
    let in_comment = cut < full.len()
        && matches
            .iter()
            .any(|range| range.start < full.len() && range.end > cut);
    if cut >= full.len() || in_comment {
        full.to_string()
    } else {
        full[..cut].trim_end().to_string()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScriptChips {
    pub book_short: Option<String>,
    pub book_full: Option<String>,
    pub shot_chip: Option<String>,
    pub shot_full: Option<String>,
}

fn comment_inners_from(text: &str, cut: usize) -> Vec<&str> {
    comment_spans(text)
        .into_iter()
        .filter(|span| span.start >= cut)
        .filter_map(|span| {
            let inner = text.get(span.start + 4..span.end.saturating_sub(3))?;
            Some(inner.trim())
        })
        .collect()
}

fn parse_book(inner: &str) -> Option<(String, String)> {
    let rest = inner.trim().strip_prefix('[')?.strip_suffix(']')?.trim();
    let rest = rest.strip_prefix("book")?.trim_start_matches(':').trim();
    if rest.is_empty() {
        return None;
    }
    let short = rest.split(',').next()?.trim();
    if short.is_empty() {
        return None;
    }
    Some((format!("§ {short}"), rest.to_string()))
}

fn is_shot_id(token: &str) -> bool {
    let mut chars = token.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && token.chars().any(|c| c.is_ascii_digit())
        && token.chars().all(|c| c.is_ascii_alphanumeric())
}

fn parse_shot(inner: &str) -> Option<(String, String)> {
    let rest = inner.trim().strip_prefix("SHOT:")?.trim();
    if rest.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    for token in rest.split_whitespace() {
        if is_shot_id(token) {
            ids.push(token);
        } else {
            break;
        }
    }
    let chip = if ids.is_empty() {
        format!("▣ {}", rest.split_whitespace().next().unwrap_or(rest))
    } else {
        format!("▣ {}", ids.join(" "))
    };
    Some((chip, rest.to_string()))
}

/// Chips from trailing comments only. Book text is shortened at the first comma.
pub(crate) fn script_chips(full: &str) -> ScriptChips {
    let cut = trailing_comment_start(full);
    let mut chips = ScriptChips::default();
    for inner in comment_inners_from(full, cut) {
        if chips.book_short.is_none()
            && let Some((short, book)) = parse_book(inner)
        {
            chips.book_short = Some(short);
            chips.book_full = Some(book);
        }
        if chips.shot_chip.is_none()
            && let Some((chip, shot)) = parse_shot(inner)
        {
            chips.shot_chip = Some(chip);
            chips.shot_full = Some(shot);
        }
    }
    chips
}

/// Speaker index with the most turns. Ties go to the lower index.
pub(crate) fn dominant_speaker(counts: &[usize]) -> usize {
    counts
        .iter()
        .enumerate()
        .min_by_key(|(index, count)| (std::cmp::Reverse(**count), *index))
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn speaker_counts(episode: &Episode) -> Vec<usize> {
    let mut counts = vec![0; episode.speakers.len()];
    for turn in &episode.turns {
        if let Some(slot) = counts.get_mut(turn.speaker_idx) {
            *slot += 1;
        }
    }
    counts
}

pub(crate) fn chat_bubble_width(content_width: f32) -> f32 {
    let room = (content_width - t::CHAT_SIDE_INSET * 2.0 - t::CHAT_AVATAR - t::CHAT_AVATAR_GAP)
        .max(t::SPACE_16);
    let desired = (content_width * t::CHAT_BUBBLE_MAX_FRACTION).min(room);
    desired.max(t::CHAT_BUBBLE_MIN.min(room))
}

/// Left edge of a bubble. Right-side speakers sit on the trailing edge.
pub(crate) fn bubble_left(row_left: f32, row_width: f32, bubble_w: f32, right_side: bool) -> f32 {
    let left_x = row_left + t::CHAT_SIDE_INSET + t::CHAT_AVATAR + t::CHAT_AVATAR_GAP;
    let right_x = row_left + row_width - t::CHAT_SIDE_INSET - bubble_w;
    let max_x = (row_left + row_width - bubble_w).max(row_left);
    let x = if right_side { right_x } else { left_x };
    x.clamp(row_left, max_x)
}

fn initials(name: &str) -> String {
    let parts: Vec<&str> = name
        .split_whitespace()
        .filter(|part| !part.is_empty())
        .collect();
    match parts.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect::<String>().to_uppercase(),
        [first, second, ..] => {
            let mut out = String::new();
            if let Some(c) = first.chars().next() {
                out.push(c);
            }
            if let Some(c) = second.chars().next() {
                out.push(c);
            }
            out.to_uppercase()
        }
    }
}

#[derive(Default)]
pub struct TextCache {
    rows: std::collections::HashMap<usize, CachedText>,
}
struct CachedText {
    text: String,
    width: f32,
    font: egui::FontId,
    pixels_per_point: f32,
    active: Option<std::ops::Range<usize>>,
    not_heard: Vec<(usize, usize)>,
    not_heard_style: Option<read_along::NotHeardStyle>,
    transcript: read_along::Transcript,
}

struct MeasureArgs<'a> {
    turn: usize,
    text: &'a str,
    width: f32,
    active: Option<std::ops::Range<usize>>,
    not_heard: &'a [(usize, usize)],
    not_heard_style: Option<read_along::NotHeardStyle>,
}

impl TextCache {
    fn measure(&mut self, ui: &Ui, args: MeasureArgs<'_>) -> &read_along::Transcript {
        let font = t::font(t::BODY);
        let pixels_per_point = ui.ctx().pixels_per_point();
        let valid = self.rows.get(&args.turn).is_some_and(|cached| {
            cached.text == args.text
                && cached.width == args.width
                && cached.font == font
                && cached.pixels_per_point == pixels_per_point
                && cached.active == args.active
                && cached.not_heard == args.not_heard
                && cached.not_heard_style == args.not_heard_style
        });
        if !valid {
            self.rows.insert(
                args.turn,
                CachedText {
                    text: args.text.into(),
                    width: args.width,
                    font,
                    pixels_per_point,
                    active: args.active.clone(),
                    not_heard: args.not_heard.to_vec(),
                    not_heard_style: args.not_heard_style,
                    transcript: read_along::Transcript::measure(
                        ui,
                        args.text,
                        args.width,
                        args.active,
                        args.not_heard,
                        args.not_heard_style,
                    ),
                },
            );
        }
        &self.rows[&args.turn].transcript
    }
}

/// Height of the audio-clip badge row (icon + vertical pad).
fn clip_badge_row_height() -> f32 {
    t::AUDIO_CLIP_ICON + t::AUDIO_CLIP_BADGE_PAD * 2.0
}

fn paint_clip_badge(ui: &Ui, rect: Rect, clip_id: &str) -> f32 {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let label = "Audio clip";
    let label_galley = painter.layout_no_wrap(
        label.to_owned(),
        t::font(t::SECONDARY),
        t::text_audio_clip(),
    );
    let badge_w = t::AUDIO_CLIP_BADGE_PAD * 2.0
        + t::AUDIO_CLIP_ICON
        + t::AUDIO_CLIP_BADGE_GAP
        + label_galley.size().x;
    let badge_h = clip_badge_row_height();
    let badge = Rect::from_min_size(rect.min, vec2(badge_w.min(rect.width()), badge_h));
    painter.rect(
        badge,
        t::RADIUS_AUDIO_CLIP_BADGE,
        t::bg_audio_clip_badge(),
        Stroke::new(t::BORDER, t::border_default()),
        egui::StrokeKind::Inside,
    );
    let icon = Rect::from_min_size(
        pos2(
            badge.left() + t::AUDIO_CLIP_BADGE_PAD,
            badge.center().y - t::AUDIO_CLIP_ICON / 2.0,
        ),
        vec2(t::AUDIO_CLIP_ICON, t::AUDIO_CLIP_ICON),
    );
    egui::Image::new(t::icon("file-audio-13-text")).paint_at(ui, icon);
    painter.galley(
        pos2(
            icon.right() + t::AUDIO_CLIP_BADGE_GAP,
            badge.center().y - label_galley.size().y / 2.0,
        ),
        label_galley,
        t::text_audio_clip(),
    );
    let id_x = badge.right() + t::SPACE_8;
    if id_x < rect.right() {
        let id_galley =
            painter.layout_no_wrap(clip_id.to_owned(), t::mono(t::NUMERIC), t::text_muted());
        painter.galley(
            pos2(id_x, badge.center().y - id_galley.size().y / 2.0),
            id_galley,
            t::text_muted(),
        );
    }
    badge_h
}

fn meta_line_height(ui: &Ui) -> f32 {
    let text = t::line_height(ui, t::mono(t::NUMERIC));
    let chip = t::line_height(ui, t::font(t::CAPTION)) + t::CHAT_CHIP_PAD_Y * 2.0;
    text.max(chip)
}

fn bubble_body_height(
    ui: &Ui,
    name: bool,
    text_h: f32,
    clip: bool,
    heard: Option<&str>,
    misheard: bool,
    rendering: bool,
    verdict_controls: bool,
    human_heard_edit: bool,
    inner_w: f32,
) -> f32 {
    let mut height = t::CHAT_ROW_GAP;
    if name {
        height += t::CHAT_AVATAR + t::CHAT_NAME_GAP;
    }
    height += t::CHAT_BUBBLE_PAD_Y * 2.0;
    if clip {
        height += clip_badge_row_height() + t::AUDIO_CLIP_BADGE_MARGIN * 2.0;
    }
    height += text_h;
    if let Some(heard) = heard {
        height += t::SPACE_4
            + t::wrapped_height(
                ui,
                &format!("Heard: {heard}"),
                t::font(t::CAPTION),
                inner_w.max(t::SPACE_16),
            );
    }
    if misheard {
        height += t::SPACE_2 + t::line_height(ui, t::font(t::CAPTION));
    }
    if rendering {
        height += t::SPACE_4 + t::PROGRESS_HEIGHT;
    }
    if verdict_controls {
        height += t::SPACE_8 + t::BUTTON_HEIGHT;
    }
    if human_heard_edit {
        height += t::SPACE_8 + t::BUTTON_HEIGHT;
    }
    height += t::SPACE_4 + meta_line_height(ui);
    height
}

struct RowOffsets(Vec<f32>);
impl RowOffsets {
    fn new(heights: impl IntoIterator<Item = f32>) -> Self {
        let mut offsets = vec![0.0];
        for height in heights {
            offsets.push(offsets.last().unwrap() + height);
        }
        Self(offsets)
    }
    fn top(&self, row: usize) -> f32 {
        self.0[row]
    }
    fn height(&self, row: usize) -> f32 {
        self.0[row + 1] - self.0[row]
    }
    fn total(&self) -> f32 {
        *self.0.last().unwrap()
    }
    fn scroll_to(&self, row: usize) -> f32 {
        self.top(row)
    }
    fn visible(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let count = self.0.len() - 1;
        let start = self
            .0
            .partition_point(|offset| *offset <= top)
            .saturating_sub(1)
            .min(count);
        let end = self.0.partition_point(|offset| *offset < bottom).min(count);
        start..end.max(start)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BubbleAction {
    Play(usize),
    Regenerate(usize),
    Note(usize),
    Edit(usize),
    SoundsRight(usize),
    Heard(usize),
    HeardSave,
    HeardCancel,
    UndoVerdict(usize),
    Verify(usize),
}

/// The "I heard…" line. `Some(true)` saves (Enter), `Some(false)` cancels (Escape).
pub(crate) fn heard_field(
    ui: &mut Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    draft: &mut crate::human_verdicts::Draft,
) -> Option<bool> {
    let response = ui.add(
        egui::TextEdit::singleline(&mut draft.text)
            .id_salt(salt)
            .desired_width(f32::INFINITY),
    );
    if draft.focus {
        response.request_focus();
        draft.focus = false;
    }
    if !response.lost_focus() {
        return None;
    }
    ui.input(|input| {
        if input.key_pressed(egui::Key::Enter) {
            Some(true)
        } else if input.key_pressed(egui::Key::Escape) {
            Some(false)
        } else {
            None
        }
    })
}

fn find_ranges(
    idx: usize,
    raw: &str,
    matcher: Option<&crate::find::Matcher>,
    options: &crate::find::Options,
) -> Vec<crate::find::Occurrence> {
    matcher.map_or_else(Vec::new, |matcher| {
        crate::find::occurrences(idx, raw, matcher, options)
    })
}

fn heard_line(turn: &Turn, stale: bool, regenerated: bool) -> Option<String> {
    if let Some(applied) = &turn.human_verdict
        && applied.verdict == crate::human_verdicts::Verdict::AudioWrong
    {
        return applied
            .human_heard
            .clone()
            .filter(|heard| !heard.is_empty());
    }
    if turn.verification != V::Failed || stale || regenerated {
        return None;
    }
    turn.verify
        .as_ref()
        .map(|verify| condense_heard(&verify.heard))
        .filter(|heard| !heard.is_empty())
}

const HEARD_MAX_CHARS: usize = 220;

/// Whisper loops on silence ("Oh Oh Oh ... Five Five"). Collapse runs of three or more
/// identical words into "word ×n" and cap the line, so a loop cannot fill the bubble.
fn condense_heard(heard: &str) -> String {
    let words: Vec<&str> = heard.split_whitespace().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let mut j = i + 1;
        while j < words.len() && words[j].eq_ignore_ascii_case(words[i]) {
            j += 1;
        }
        if j - i >= 3 {
            out.push(format!("{} ×{}", words[i], j - i));
        } else {
            out.extend(words[i..j].iter().map(|w| (*w).to_owned()));
        }
        i = j;
    }
    let text = out.join(" ");
    if text.chars().count() <= HEARD_MAX_CHARS {
        return text;
    }
    let mut cut: String = text.chars().take(HEARD_MAX_CHARS).collect();
    if let Some(space) = cut.rfind(' ') {
        cut.truncate(space);
    }
    format!("{cut} …")
}

fn maybe_misheard(episode: &Episode, turn: &Turn, stale: bool, regenerated: bool) -> bool {
    turn.verification == V::Failed
        && !stale
        && !regenerated
        && episode
            .stress_ensemble
            .get(&turn.id)
            .is_some_and(|entry| entry.summary == "likely_recognition")
}

#[expect(clippy::too_many_arguments)]
pub fn show(
    ui: &mut Ui,
    episode: &Episode,
    visible: &[usize],
    cache: &mut TextCache,
    selected: Option<usize>,
    playing: Option<usize>,
    read_position: Option<u64>,
    scroll_to: Option<usize>,
    failed_only: bool,
    multi: &std::collections::BTreeSet<usize>,
    edited: &[usize],
    regenerated: &[usize],
    needs_review: &[bool],
    note_counts: &[usize],
    mismatch: bool,
    find: &crate::find_replace::FindReplace,
    query: &str,
    options: &crate::find::Options,
    editing: &mut Editing,
    edit_mode: EditMode,
    enabled: bool,
    progress: Option<&crate::progress::Progress>,
    mut draft: Option<&mut crate::human_verdicts::Draft>,
) -> (
    Option<(usize, bool)>,
    Option<editing::Action>,
    Option<BubbleAction>,
) {
    let matcher = crate::find::Matcher::new(query, options).ok();
    let dominant = dominant_speaker(&speaker_counts(episode));
    let mut area = ui.max_rect();
    if mismatch {
        let banner = Rect::from_min_size(area.min, vec2(area.width(), t::EDITOR_BANNER_HEIGHT));
        let mut banner_ui = view::region(
            ui,
            "script_count_banner",
            banner.shrink(t::SPACE_8),
            t::bg_raised(),
        );
        banner_ui.label(t::text(
            "Turns were added or removed since render. Re-render to sync.",
            t::SECONDARY,
            t::accent(),
        ));
        area.min.y = banner.bottom();
    }

    let footer = Rect::from_min_max(
        pos2(area.left(), area.bottom() - t::CHAT_FOOTER_HEIGHT),
        area.right_bottom(),
    );
    let body = Rect::from_min_max(area.min, footer.right_top());
    let mut body_ui = view::region(ui, "turn_table", body, t::bg_surface());
    body_ui.spacing_mut().item_spacing.y = 0.0;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt("turn_rows")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, false]);
    let content_width = (body.width() - body_ui.spacing().scroll.allocated_width()).max(0.0);
    let layout_inner =
        (chat_bubble_width(content_width) - t::CHAT_BUBBLE_PAD_X * 2.0).max(t::SPACE_16);
    let width_id = egui::Id::new("turn_table_transcript_w");
    let transcript_width = body_ui.ctx().data(|data| {
        data.get_temp::<f32>(width_id)
            .map(|painted| painted.min(layout_inner))
            .unwrap_or(layout_inner)
    });
    let editor_height_id = egui::Id::new("turn_table_row_editor_h");
    let editor_turn = (edit_mode == EditMode::Row)
        .then(|| editing.draft.as_ref().map(|draft| draft.turn))
        .flatten();
    let editor_inner =
        (content_width - t::CHAT_SIDE_INSET * 2.0 - t::CHAT_BUBBLE_PAD_X * 2.0).max(t::SPACE_16);
    let editor_height = editing.draft.as_ref().map_or(0.0, |draft| {
        let warnings = crate::tags::spans(&draft.text, &editing.registry)
            .iter()
            .map(|span| span.messages.len())
            .sum();
        let estimate = editing::row_editor_block_height(
            &body_ui,
            &draft.text,
            editor_inner,
            Some(draft),
            warnings,
        );
        let measured = body_ui
            .ctx()
            .data(|data| data.get_temp::<(usize, f32)>(editor_height_id))
            .filter(|(turn, _)| *turn == draft.turn)
            .map_or(0.0, |(_, height)| height);
        estimate.max(measured)
    });
    let field_height = editing.draft.as_ref().map_or(0.0, |draft| {
        editing::inline_field_height(&body_ui, &draft.text, editor_inner)
    });
    let heights = visible.iter().enumerate().map(|(row, &idx)| {
        let draft_above = edit_mode == EditMode::Row
            && editing
                .k
                .new_turn
                .as_ref()
                .is_some_and(|draft| draft.position == idx);
        let draft_h = if draft_above {
            t::NEW_TURN_ROW_HEIGHT
        } else {
            0.0
        };
        if editor_turn == Some(idx) {
            return editor_height + draft_h;
        }
        let turn = &episode.turns[idx];
        let raw = editing.body(idx).unwrap_or(&turn.first_words);
        let found = find_ranges(idx, raw, matcher.as_ref(), options);
        let ranges: Vec<Range<usize>> = found.iter().map(|hit| hit.displayed.clone()).collect();
        let full = script::display_body(raw);
        let text = bubble_display(&full, &ranges);
        let clip = script::clip_id(raw);
        let active = read_position
            .filter(|_| playing == Some(idx))
            .and_then(|position| {
                let turn_id = &turn.id;
                let position =
                    crate::word_timings::manifest_position(&episode.manifest.turns[idx], position);
                if clip.is_some() {
                    let words = episode.clip_transcripts.row_words(turn_id)?;
                    read_along::word_mapping(&text, &words)?;
                    read_along::active_range(&text, &words, position)
                } else {
                    let words = episode.read_along.words(turn_id)?;
                    read_along::active_range(&text, words, position)
                }
            });
        let marks = not_heard_ranges(episode, turn, &text);
        let mark_style = (!marks.is_empty()).then(|| not_heard_style(edit_mode));
        let transcript = cache.measure(
            &body_ui,
            MeasureArgs {
                turn: idx,
                text: &text,
                width: transcript_width,
                active,
                not_heard: &marks,
                not_heard_style: mark_style,
            },
        );
        let stale = turn_stress_stale(episode, turn);
        let regen_flag = regenerated.contains(&idx);
        let heard = heard_line(turn, stale, regen_flag);
        let misheard = maybe_misheard(episode, turn, stale, regen_flag);
        let rendering = progress.is_some_and(|item| item.current == Some(turn.index));
        let verdict_controls = turn.verification == V::Failed || turn.human_verdict.is_some();
        let name = row == 0 || episode.turns[visible[row - 1]].speaker_idx != turn.speaker_idx;
        draft_h
            + bubble_body_height(
                &body_ui,
                name,
                transcript.height(),
                clip.is_some(),
                heard.as_deref(),
                misheard,
                rendering,
                verdict_controls,
                draft.as_ref().is_some_and(|draft| draft.turn == idx),
                transcript_width,
            )
    });
    let rows = RowOffsets::new(heights);
    if let Some(position) = scroll_to.and_then(|idx| visible.iter().position(|v| *v == idx)) {
        scroll = scroll.vertical_scroll_offset(rows.scroll_to(position));
    }
    let mut clicked = None;
    let mut edit_action = None;
    let mut bubble_action = None;
    let mut displayed = 0..0;
    scroll.show_viewport(&mut body_ui, |ui, viewport| {
        ui.set_height(rows.total());
        let origin = ui.max_rect().min;
        let width = ui.available_width();
        displayed = rows.visible(viewport.top(), viewport.bottom());
        for row in displayed.clone() {
            let idx = visible[row];
            let row_rect = Rect::from_min_size(
                origin + vec2(0.0, rows.top(row)),
                vec2(width, rows.height(row)),
            );
            let draft_above = edit_mode == EditMode::Row
                && editing
                    .k
                    .new_turn
                    .as_ref()
                    .is_some_and(|draft| draft.position == idx);
            let row_rect = if draft_above {
                let draft_rect = Rect::from_min_size(
                    row_rect.min,
                    vec2(row_rect.width(), t::NEW_TURN_ROW_HEIGHT),
                );
                let mut draft_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("new_turn", idx))
                        .max_rect(draft_rect),
                );
                draft_ui
                    .painter()
                    .rect_filled(draft_rect, 0, t::bg_selected());
                crate::phase_k::new_editor(&mut draft_ui, editing, false);
                Rect::from_min_max(pos2(row_rect.left(), draft_rect.bottom()), row_rect.max)
            } else {
                row_rect
            };
            let mut row_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("row", idx))
                    .max_rect(row_rect),
            );
            let ui = &mut row_ui;
            let (rect, response) = ui.allocate_exact_size(row_rect.size(), Sense::click());
            if crate::phase_k::open_row_menu_with_heard(
                &response,
                editing,
                idx,
                enabled,
                editing.k.context_capture && selected == Some(idx),
                !episode.turns[idx].wav_paths.is_empty(),
            ) {
                bubble_action = Some(BubbleAction::Heard(idx));
            }
            if editor_turn == Some(idx) {
                let editor_rect = rect.shrink2(vec2(t::CHAT_SIDE_INSET, t::SPACE_4));
                let mut editor_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("row_editor")
                        .max_rect(editor_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                editor_ui.set_clip_rect(editor_rect.intersect(ui.clip_rect()));
                edit_action =
                    editing::inline_editor(&mut editor_ui, editing, field_height, enabled);
                let needed = editor_ui.min_rect().bottom() + t::SPACE_4 - rect.top();
                if needed > rect.height() + 0.5 {
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(editor_height_id, (idx, needed)));
                    ui.ctx().request_repaint();
                }
                if response.clicked() || response.double_clicked() {
                    clicked = Some((idx, response.double_clicked()));
                }
                continue;
            }

            let turn = &episode.turns[idx];
            let speaker = episode.speakers.get(turn.speaker_idx);
            let raw = editing.body(idx).unwrap_or(&turn.first_words);
            let found = find_ranges(idx, raw, matcher.as_ref(), options);
            let ranges: Vec<Range<usize>> = found.iter().map(|hit| hit.displayed.clone()).collect();
            let full = script::display_body(raw);
            let text = bubble_display(&full, &ranges);
            let (row_active, row_marks, row_style) = {
                let cached = cache.rows.get(&idx);
                (
                    cached.and_then(|cached| cached.active.clone()),
                    cached
                        .map(|cached| cached.not_heard.clone())
                        .unwrap_or_default(),
                    cached.and_then(|cached| cached.not_heard_style),
                )
            };
            let bubble_w = if editor_turn == Some(idx) {
                (width - t::CHAT_SIDE_INSET * 2.0).max(t::SPACE_16)
            } else {
                chat_bubble_width(width)
            };
            let inner_w = (bubble_w - t::CHAT_BUBBLE_PAD_X * 2.0).max(t::SPACE_16);
            ui.ctx()
                .data_mut(|data| data.insert_temp(width_id, inner_w));
            let transcript = cache.measure(
                ui,
                MeasureArgs {
                    turn: idx,
                    text: &text,
                    width: inner_w,
                    active: row_active,
                    not_heard: &row_marks,
                    not_heard_style: row_style,
                },
            );
            let right_side = turn.speaker_idx == dominant;
            let name = row == 0 || episode.turns[visible[row - 1]].speaker_idx != turn.speaker_idx;
            let stale = turn_stress_stale(episode, turn);
            let regen_flag = regenerated.contains(&idx);
            let heard = heard_line(turn, stale, regen_flag);
            let misheard = maybe_misheard(episode, turn, stale, regen_flag);
            let rendering = progress.is_some_and(|item| item.current == Some(turn.index));
            let queued = !rendering
                && turn.verification == V::MissingAudio
                && progress.is_some_and(|item| !item.completed.contains(&turn.index));
            let failed_take = turn.verification == V::Failed && !stale && !regen_flag;
            let regen = edit_mode == EditMode::Row && (edited.contains(&idx) || failed_take);
            let bubble_x = bubble_left(rect.left(), rect.width(), bubble_w, right_side);
            let mut y = rect.top() + t::CHAT_ROW_GAP;
            if name {
                paint_speaker_line(ui, speaker, right_side, bubble_x, bubble_w, y);
                y += t::CHAT_AVATAR + t::CHAT_NAME_GAP;
            }
            let bubble = Rect::from_min_max(
                pos2(bubble_x, y),
                pos2(bubble_x + bubble_w, rect.bottom().max(y)),
            );
            let highlighted = selected == Some(idx) || playing == Some(idx) || multi.contains(&idx);
            let failed = turn.verification == V::Failed && !rendering;
            let review = needs_review.get(idx).copied().unwrap_or(false);
            if review {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Turn {} needs review", turn.index),
                    )
                });
            }
            let fill = if failed {
                t::bg_danger_row()
            } else if review {
                t::bg_review_row()
            } else if highlighted {
                t::bg_selected()
            } else {
                t::bg_raised()
            };
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            if turn.verification == V::MissingAudio {
                painter.rect_filled(bubble, t::CHAT_BUBBLE_RADIUS, fill);
                let outline = bubble.shrink(t::BORDER);
                let points = [
                    outline.left_top(),
                    outline.right_top(),
                    outline.right_bottom(),
                    outline.left_bottom(),
                    outline.left_top(),
                ];
                painter.add(egui::Shape::dashed_line(
                    &points,
                    Stroke::new(t::BORDER, t::text_subtle()),
                    t::CHAT_DASH,
                    t::CHAT_DASH,
                ));
            } else {
                let stroke = if highlighted {
                    Stroke::new(t::CHAT_SELECT_STROKE, t::accent())
                } else if failed {
                    Stroke::new(t::BORDER, t::status_failed())
                } else {
                    Stroke::new(t::BORDER, t::border_default())
                };
                painter.rect(
                    bubble,
                    t::CHAT_BUBBLE_RADIUS,
                    fill,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
            let mut inner_y = bubble.top() + t::CHAT_BUBBLE_PAD_Y;
            let inner_left = bubble.left() + t::CHAT_BUBBLE_PAD_X;
            let inner = Rect::from_min_max(
                pos2(inner_left, inner_y),
                pos2(
                    bubble.right() - t::CHAT_BUBBLE_PAD_X,
                    bubble.bottom() - t::CHAT_BUBBLE_PAD_Y,
                ),
            );
            if let Some(id) = script::clip_id(raw) {
                let used = paint_clip_badge(ui, inner, id);
                inner_y += used + t::AUDIO_CLIP_BADGE_MARGIN * 2.0;
            }
            let text_rect = Rect::from_min_size(
                pos2(inner_left, inner_y),
                vec2(inner_w, transcript.height()),
            );
            let highlights: Vec<_> = found
                .iter()
                .filter(|hit| hit.displayed.end <= text.len())
                .cloned()
                .collect();
            let current = find.current.and_then(|i| find.matches.get(i));
            paint_matches(ui, text_rect, transcript, &text, &highlights, current);
            transcript.paint(ui, text_rect);
            inner_y = text_rect.bottom();
            if let Some(heard) = heard {
                inner_y += t::SPACE_4;
                let heard_label = if turn.human_verdict.is_some() {
                    format!("You heard: {heard}")
                } else {
                    format!("Heard: {heard}")
                };
                let heard_h = t::wrapped_height(ui, &heard_label, t::font(t::CAPTION), inner_w);
                paint_wrapped(
                    ui,
                    Rect::from_min_size(pos2(inner_left, inner_y), vec2(inner_w, heard_h)),
                    &heard_label,
                    t::font(t::CAPTION),
                    t::status_failed(),
                );
                inner_y += heard_h;
            }
            if misheard {
                inner_y += t::SPACE_2;
                let line_h = t::line_height(ui, t::font(t::CAPTION));
                view::line(
                    ui,
                    Rect::from_min_size(pos2(inner_left, inner_y), vec2(inner_w, line_h)),
                    "maybe misheard",
                    t::font(t::CAPTION),
                    t::text_muted(),
                );
                inner_y += line_h;
            }
            if turn.verification == V::Failed || turn.human_verdict.is_some() {
                inner_y += t::SPACE_8;
                let controls =
                    Rect::from_min_size(pos2(inner_left, inner_y), vec2(inner_w, t::BUTTON_HEIGHT));
                let mut controls_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("human_verdict", idx))
                        .max_rect(controls)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                if turn.human_verdict.is_some() {
                    if t::secondary_button(&mut controls_ui, "Undo", None, enabled).clicked() {
                        bubble_action = Some(BubbleAction::UndoVerdict(idx));
                    }
                } else {
                    if t::secondary_button(&mut controls_ui, "Sounds right", None, enabled)
                        .clicked()
                    {
                        bubble_action = Some(BubbleAction::SoundsRight(idx));
                    }
                    if t::secondary_button(&mut controls_ui, "I heard…", None, enabled).clicked()
                    {
                        bubble_action = Some(BubbleAction::Heard(idx));
                    }
                }
                inner_y += t::BUTTON_HEIGHT;
            }
            if let Some(draft) = draft.as_deref_mut().filter(|draft| draft.turn == idx) {
                inner_y += t::SPACE_8;
                let edit_rect =
                    Rect::from_min_size(pos2(inner_left, inner_y), vec2(inner_w, t::BUTTON_HEIGHT));
                let mut edit_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("human_heard_edit", idx))
                        .max_rect(edit_rect),
                );
                match heard_field(&mut edit_ui, ("human_heard_field", idx), draft) {
                    Some(true) => bubble_action = Some(BubbleAction::HeardSave),
                    Some(false) => bubble_action = Some(BubbleAction::HeardCancel),
                    None => {}
                }
            }
            if rendering {
                inner_y += t::SPACE_4;
                let track = Rect::from_min_size(
                    pos2(inner_left, inner_y),
                    vec2(inner_w, t::PROGRESS_HEIGHT),
                );
                painter.rect_filled(track, t::RADIUS_SEEK_TRACK, t::bg_control());
                let fraction = progress.map_or(0.0, |item| {
                    if item.total == 0 {
                        0.0
                    } else {
                        item.n as f32 / item.total as f32
                    }
                });
                let fill_w = track.width() * fraction.clamp(0.0, 1.0);
                painter.rect_filled(
                    Rect::from_min_size(track.min, vec2(fill_w, track.height())),
                    t::RADIUS_SEEK_TRACK,
                    t::accent(),
                );
            }
            let meta_h = meta_line_height(ui);
            let mut meta_rect = Rect::from_min_size(
                pos2(inner_left, bubble.bottom() - t::CHAT_BUBBLE_PAD_Y - meta_h),
                vec2(inner_w, meta_h),
            );
            // Out-of-date audio gets a small regenerate icon at the end of the footer.
            let regen_icon = regen.then(|| {
                let rect = Rect::from_center_size(
                    pos2(
                        meta_rect.right() - t::CHAT_FOOTER_ICON / 2.0,
                        meta_rect.center().y,
                    ),
                    vec2(t::CHAT_FOOTER_ICON, t::CHAT_FOOTER_ICON),
                );
                meta_rect.max.x -= t::CHAT_FOOTER_ICON + t::SPACE_4;
                rect
            });
            let mut chips = Vec::new();
            let scripted = script_chips(&full);
            if let Some(book) = scripted.book_short {
                chips.push((book, t::text_muted()));
            }
            if let Some(shot) = scripted.shot_chip {
                chips.push((shot, t::text_muted()));
            }
            let notes = note_counts.get(idx).copied().unwrap_or(0);
            if notes > 0 {
                chips.push((format!("⚑ {notes}"), t::note()));
            }
            if rendering {
                let engine = progress.map(|item| item.engine.as_str()).unwrap_or("");
                let label = if engine.is_empty() {
                    "rendering".to_string()
                } else {
                    format!("rendering · {engine}")
                };
                chips.push((label, t::accent()));
            } else if queued {
                chips.push(("queued".into(), t::text_subtle()));
            }
            let mark = if rendering {
                None
            } else if turn.human_verdict.as_ref().is_some_and(|verdict| {
                verdict.verdict == crate::human_verdicts::Verdict::SoundsRight
            }) {
                Some(("✓ you", t::status_passed()))
            } else if turn.human_verdict.as_ref().is_some_and(|verdict| {
                verdict.verdict == crate::human_verdicts::Verdict::AudioWrong
            }) {
                Some(("confirmed by you", t::status_failed()))
            } else if turn.verification == V::Passed
                && !stale
                && !edited.contains(&idx)
                && !regen_flag
            {
                Some(("✓", t::status_passed()))
            } else if turn.verification == V::Failed {
                Some(("×", t::status_failed()))
            } else {
                None
            };
            let dur = turn.end_ms.saturating_sub(turn.start_ms) as f64 / 1000.0;
            let meta = format!(
                "{} · {} · {dur:.1}s",
                turn.index,
                view::duration(turn.start_ms)
            );
            paint_meta(ui, meta_rect, &chips, &meta, mark);
            let show_strip = editor_turn != Some(idx)
                && (response.contains_pointer()
                    || selected == Some(idx)
                    || response.context_menu_opened());
            let mut strip_click = false;
            if show_strip {
                strip_click = paint_action_strip(
                    ui,
                    bubble,
                    idx,
                    playing == Some(idx),
                    enabled,
                    !turn.wav_paths.is_empty(),
                    review,
                    editing,
                    &mut bubble_action,
                );
            }
            if let Some(icon_rect) = regen_icon {
                let response = ui
                    .interact(icon_rect, ui.id().with(("regen_icon", idx)), Sense::click())
                    .on_hover_text(if failed_take {
                        "Verification failed. Redo this take."
                    } else {
                        "Audio is out of date. Regenerate this turn."
                    });
                egui::Image::new(t::icon("rotate-cw-16-text"))
                    .tint(if response.hovered() || failed_take {
                        t::accent()
                    } else {
                        t::text_subtle()
                    })
                    .paint_at(ui, icon_rect);
                if response.clicked() && enabled {
                    bubble_action = Some(BubbleAction::Regenerate(idx));
                    strip_click = true;
                }
            }
            if strip_click {
                clicked = Some((idx, false));
            } else if response.clicked() || response.double_clicked() {
                clicked = Some((idx, response.double_clicked()));
            }
        }
    });

    if visible.is_empty() {
        view::line(
            ui,
            body.shrink(t::SPACE_16),
            "No turns match these filters.",
            t::font(t::BODY),
            t::text_muted(),
        );
    }
    let range = displayed;
    let summary = if failed_only {
        format!(
            "{} failures · {} passed · {} missing audio",
            episode.count(V::Failed),
            episode.count(V::Passed),
            episode.count(V::MissingAudio)
        )
    } else {
        format!(
            "Showing {}–{} of {} turns{}",
            if visible.is_empty() {
                0
            } else {
                range.start + 1
            },
            range.end,
            visible.len(),
            if visible.len() != episode.turns.len() {
                format!(" · {} total", episode.turns.len())
            } else {
                String::new()
            }
        )
    };
    let footer = footer.shrink2(vec2(t::SPACE_16, 0.0));
    let mut left = footer;
    left.max.x = footer.center().x;
    view::line(ui, left, &summary, t::font(t::SECONDARY), t::text_subtle());
    let right = Rect::from_min_max(pos2(footer.center().x, footer.top()), footer.max);
    let hint = if failed_only {
        episode
            .stress_mtime
            .and_then(|stamp| stamp.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|stamp| {
                format!(
                    "Last verified {:02}:{:02} UTC",
                    stamp.as_secs() / 3600 % 24,
                    stamp.as_secs() / 60 % 60
                )
            })
            .unwrap_or_else(|| "Not verified".into())
    } else {
        "↑ ↓  Select turn".into()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(hint, t::font(t::SECONDARY), t::text_subtle());
    ui.painter().galley(
        pos2(
            (right.right() - galley.size().x).max(right.left()),
            right.center().y - galley.size().y / 2.0,
        ),
        galley,
        t::text_subtle(),
    );
    (clicked, edit_action, bubble_action)
}

fn paint_speaker_line(
    ui: &Ui,
    speaker: Option<&crate::episode::Speaker>,
    right_side: bool,
    bubble_x: f32,
    bubble_w: f32,
    y: f32,
) {
    let name = speaker
        .map(|speaker| speaker.name.as_str())
        .unwrap_or("Speaker");
    let colour = speaker
        .map(|speaker| t::speaker_colour(speaker.colour_idx))
        .unwrap_or_else(t::text_muted);
    let painter = ui.painter();
    if right_side {
        let galley = painter.layout_no_wrap(name.to_owned(), t::font(t::SPEAKER_LABEL), colour);
        painter.galley(
            pos2(
                bubble_x + bubble_w - galley.size().x,
                y + (t::CHAT_AVATAR - galley.size().y) / 2.0,
            ),
            galley,
            colour,
        );
        return;
    }
    let center = pos2(
        bubble_x - t::CHAT_AVATAR_GAP - t::CHAT_AVATAR / 2.0,
        y + t::CHAT_AVATAR / 2.0,
    );
    painter.circle_filled(
        center,
        t::CHAT_AVATAR / 2.0,
        colour.gamma_multiply(t::CHAT_AVATAR_FILL),
    );
    painter.circle_stroke(center, t::CHAT_AVATAR / 2.0, Stroke::new(t::BORDER, colour));
    let mark = initials(name);
    let mark_galley = painter.layout_no_wrap(mark, t::bold(t::CAPTION), colour);
    painter.galley(
        pos2(
            center.x - mark_galley.size().x / 2.0,
            center.y - mark_galley.size().y / 2.0,
        ),
        mark_galley,
        colour,
    );
    let name_galley = painter.layout_no_wrap(name.to_owned(), t::font(t::SPEAKER_LABEL), colour);
    painter.galley(
        pos2(
            center.x + t::CHAT_AVATAR / 2.0 + t::CHAT_AVATAR_GAP,
            center.y - name_galley.size().y / 2.0,
        ),
        name_galley,
        colour,
    );
}

fn paint_wrapped(ui: &Ui, rect: Rect, text: &str, font: egui::FontId, colour: Color32) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = rect.width().max(0.0);
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color: colour,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(rect.min, galley, colour);
}

fn paint_meta(
    ui: &Ui,
    rect: Rect,
    chips: &[(String, Color32)],
    meta: &str,
    mark: Option<(&str, Color32)>,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let meta_galley =
        painter.layout_no_wrap(meta.to_owned(), t::mono(t::NUMERIC), t::text_subtle());
    let mark_galley = mark.map(|(glyph, colour)| {
        painter.layout_no_wrap(format!(" {glyph}"), t::font(t::CAPTION), colour)
    });
    let mark_w = mark_galley
        .as_ref()
        .map_or(0.0, |galley| galley.size().y.max(galley.size().x));
    let meta_w = meta_galley.size().x + t::SPACE_4 + mark_w;
    let meta_x = (rect.right() - meta_w).max(rect.left());
    painter.galley(
        pos2(meta_x, rect.center().y - meta_galley.size().y / 2.0),
        meta_galley,
        t::text_subtle(),
    );
    if let (Some(galley), Some((_, colour))) = (mark_galley, mark) {
        painter.galley(
            pos2(
                meta_x + meta_w - galley.size().x,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            colour,
        );
    }
    let chips_rect = Rect::from_min_max(
        rect.min,
        pos2((meta_x - t::SPACE_8).max(rect.left()), rect.bottom()),
    );
    let mut x = chips_rect.left();
    for (label, colour) in chips {
        if x >= chips_rect.right() {
            break;
        }
        let symbol = label.starts_with('▣') || label.starts_with('⚑');
        let text = if symbol {
            label.chars().skip(1).collect::<String>()
        } else {
            label.clone()
        };
        let galley = painter.layout_no_wrap(text, t::font(t::CAPTION), *colour);
        let chip_w = galley.size().x + t::CHAT_CHIP_PAD_X * 2.0 + if symbol { 12.0 } else { 0.0 };
        let chip_h = galley.size().y + t::CHAT_CHIP_PAD_Y * 2.0;
        if x > chips_rect.left() && x + chip_w > chips_rect.right() {
            break;
        }
        let chip = Rect::from_min_size(
            pos2(x, rect.center().y - chip_h / 2.0),
            vec2(chip_w.min((chips_rect.right() - x).max(0.0)), chip_h),
        );
        painter.rect_filled(chip, t::CHAT_CHIP_RADIUS, t::bg_control());
        if symbol {
            paint_chip_symbol(
                ui,
                Rect::from_center_size(
                    pos2(chip.left() + t::CHAT_CHIP_PAD_X + 5.0, chip.center().y),
                    vec2(10.0, 10.0),
                ),
                label.starts_with('⚑'),
                *colour,
            );
        }
        painter.galley(
            pos2(
                chip.left() + t::CHAT_CHIP_PAD_X + if symbol { 12.0 } else { 0.0 },
                chip.center().y - galley.size().y / 2.0,
            ),
            galley,
            *colour,
        );
        x = chip.right() + t::SPACE_4;
    }
}

fn paint_action_strip(
    ui: &mut Ui,
    bubble: Rect,
    idx: usize,
    playing: bool,
    enabled: bool,
    has_audio: bool,
    needs_review: bool,
    editing: &mut Editing,
    action: &mut Option<BubbleAction>,
) -> bool {
    let strip = action_strip_rect(bubble);
    ui.painter()
        .rect_filled(strip, t::RADIUS_CONTROL, t::bg_surface());
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("bubble_actions", idx))
            .max_rect(strip.shrink2(vec2(t::SPACE_4, t::SPACE_2)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    strip_ui.spacing_mut().item_spacing.x = t::SPACE_2;
    paint_actions(
        &mut strip_ui,
        idx,
        playing,
        enabled,
        has_audio,
        needs_review,
        editing,
        action,
    )
}

fn action_strip_rect(bubble: Rect) -> Rect {
    let count = 6.0;
    let strip_w = t::CHAT_ACTION * count + t::SPACE_2 * (count - 1.0) + t::SPACE_4 * 2.0;
    Rect::from_min_size(
        pos2(
            (bubble.right() - t::SPACE_4 - strip_w).max(bubble.left() + t::SPACE_4),
            bubble.top() - (t::CHAT_ACTION + t::SPACE_4) / 2.0,
        ),
        vec2(
            strip_w.min(bubble.width() - t::SPACE_8),
            t::CHAT_ACTION + t::SPACE_4,
        ),
    )
}

fn paint_actions(
    mut strip_ui: &mut Ui,
    idx: usize,
    playing: bool,
    enabled: bool,
    has_audio: bool,
    needs_review: bool,
    editing: &mut Editing,
    action: &mut Option<BubbleAction>,
) -> bool {
    let mut used = false;
    if needs_review {
        let verify = mini_label(&mut strip_ui, "✓").on_hover_text("Verify");
        verify.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Verify"));
        if verify.clicked() {
            *action = Some(BubbleAction::Verify(idx));
            used = true;
        }
    }
    let play_icon = if playing {
        "pause-16-on-accent"
    } else {
        "play-16-on-accent"
    };
    if mini_icon(&mut strip_ui, play_icon)
        .on_hover_text("Play")
        .clicked()
    {
        *action = Some(BubbleAction::Play(idx));
        used = true;
    }
    if strip_ui
        .add_enabled_ui(enabled, |ui| mini_icon(ui, "rotate-cw-16-text"))
        .inner
        .on_hover_text("Regenerate")
        .clicked()
    {
        *action = Some(BubbleAction::Regenerate(idx));
        used = true;
    }
    if mini_label(&mut strip_ui, "flag")
        .on_hover_text("Note")
        .clicked()
    {
        *action = Some(BubbleAction::Note(idx));
        used = true;
    }
    if strip_ui
        .add_enabled_ui(enabled, |ui| mini_label(ui, "E"))
        .inner
        .on_hover_text("Edit")
        .clicked()
    {
        *action = Some(BubbleAction::Edit(idx));
        used = true;
    }
    let more = mini_label(&mut strip_ui, "…").on_hover_text("More");
    egui::Popup::menu(&more).show(|ui| {
        ui.set_min_width(t::CONTEXT_MENU_WIDTH);
        if ui
            .add_enabled(has_audio && enabled, egui::Button::new("I heard…"))
            .clicked()
        {
            *action = Some(BubbleAction::Heard(idx));
            egui::Popup::close_id(ui.ctx(), more.id);
        }
        ui.separator();
        crate::phase_k::menu(ui, editing, idx, enabled);
    });
    if more.clicked() {
        used = true;
    }
    used
}

fn mini_icon(ui: &mut Ui, icon_name: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(t::CHAT_ACTION, t::CHAT_ACTION), Sense::click());
    ui.painter().rect_filled(
        rect,
        t::RADIUS_CONTROL,
        if icon_name.contains("on-accent") {
            t::accent()
        } else {
            t::bg_control()
        },
    );
    egui::Image::new(t::icon(icon_name)).paint_at(ui, rect.shrink(5.0));
    response
}

fn mini_label(ui: &mut Ui, label: &str) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(t::CHAT_ACTION, t::CHAT_ACTION), Sense::click());
    ui.painter()
        .rect_filled(rect, t::RADIUS_CONTROL, t::bg_control());
    if label == "flag" {
        paint_chip_symbol(ui, rect.shrink(6.0), true, t::note());
    } else {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            t::font(t::CAPTION),
            t::text_primary(),
        );
    }
    response
}

fn paint_chip_symbol(ui: &Ui, rect: Rect, flag: bool, colour: Color32) {
    let p = ui.painter();
    if flag {
        p.line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0, colour),
        );
        p.rect_filled(
            Rect::from_min_max(rect.min, pos2(rect.right(), rect.center().y)),
            0,
            colour,
        );
    } else {
        p.rect_stroke(rect, 1, Stroke::new(1.0, colour), egui::StrokeKind::Inside);
        p.rect_filled(rect.shrink(3.0), 0, colour);
    }
}

fn paint_matches(
    ui: &Ui,
    rect: Rect,
    transcript: &read_along::Transcript,
    text: &str,
    matches: &[crate::find::Occurrence],
    current: Option<&crate::find::Occurrence>,
) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let origin = rect.min + vec2(0.0, t::SPACE_4);
    for found in matches {
        if found.displayed.end > text.len() {
            continue;
        }
        let chars = text[..found.displayed.start].chars().count()
            ..text[..found.displayed.end].chars().count();
        let mut index = 0;
        for row in &transcript.galley.rows {
            let mut highlight = Rect::NOTHING;
            for glyph in &row.glyphs {
                if chars.contains(&index) {
                    highlight = highlight.union(Rect::from_min_size(
                        origin + row.pos.to_vec2() + vec2(glyph.pos.x, 0.0),
                        vec2(glyph.advance_width, row.size.y),
                    ));
                }
                index += 1;
            }
            if row.ends_with_newline {
                index += 1;
            }
            if highlight.is_positive() {
                if current == Some(found) {
                    painter.rect_filled(highlight, t::RADIUS_CONTROL, t::FIND_CURRENT);
                    painter.rect_stroke(
                        highlight,
                        t::RADIUS_CONTROL,
                        Stroke::new(t::BORDER, t::FIND_GOLD),
                        egui::StrokeKind::Inside,
                    );
                }
                painter.line_segment(
                    [highlight.left_bottom(), highlight.right_bottom()],
                    Stroke::new(t::BORDER, t::FIND_GOLD),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_strip_clears_text_and_fits_all_six_buttons() {
        for width in [360.0, 600.0, 900.0] {
            let bubble = Rect::from_min_size(
                pos2(12.0, t::CHAT_ROW_GAP),
                vec2(chat_bubble_width(width), 100.0),
            );
            let strip = action_strip_rect(bubble);
            assert!(strip.top() >= 0.0, "first row must not clip the strip");
            assert!(strip.top() < bubble.top() && strip.bottom() > bubble.top());
            assert!(strip.bottom() < bubble.top() + t::CHAT_BUBBLE_PAD_Y);
            assert!(strip.right() <= bubble.right());
            assert!(strip.width() >= 6.0 * t::CHAT_ACTION + 5.0 * t::SPACE_2 + 2.0 * t::SPACE_4);
            assert!(t::CHAT_NAME_GAP >= bubble.top() - strip.top());
        }
    }

    #[test]
    fn prefix_sums_mix_one_and_two_line_heights_and_scroll_to() {
        let heights = [
            t::TABLE_ROW_HEIGHT,
            t::TABLE_ROW_HEIGHT_2,
            t::TABLE_ROW_HEIGHT,
            t::TABLE_ROW_HEIGHT_2,
        ];
        let rows = RowOffsets::new(heights);
        assert_eq!(
            rows.total(),
            t::TABLE_ROW_HEIGHT * 2.0 + t::TABLE_ROW_HEIGHT_2 * 2.0
        );
        assert_eq!(rows.height(0), t::TABLE_ROW_HEIGHT);
        assert_eq!(rows.height(1), t::TABLE_ROW_HEIGHT_2);
        assert_eq!(rows.top(0), 0.0);
        assert_eq!(rows.top(1), t::TABLE_ROW_HEIGHT);
        assert_eq!(rows.top(2), t::TABLE_ROW_HEIGHT + t::TABLE_ROW_HEIGHT_2);
        assert_eq!(rows.scroll_to(2), rows.top(2));
        assert_eq!(rows.scroll_to(3), rows.top(3));
        let top = rows.top(1);
        let bottom = top + rows.height(1) - 1.0;
        assert_eq!(rows.visible(top, bottom), 1..2);
        let top = rows.top(2) + 1.0;
        let bottom = rows.top(3) + 10.0;
        assert_eq!(rows.visible(top, bottom), 2..4);
    }

    #[test]
    fn trailing_comments_keep_spoken_byte_offsets() {
        let full = "Why does the public view.\n<!-- [book Ch 0, Elite Obscuration] -->\n<!-- SHOT: G12 G17 manimgx cone -->";
        let shown = bubble_display(full, &[]);
        assert!(full.starts_with(&shown));
        assert_eq!(&full.as_bytes()[..shown.len()], shown.as_bytes());
        assert!(!shown.contains("<!--"));
        assert_eq!(shown, "Why does the public view.");
        let shot = full.find("SHOT").unwrap();
        let kept = bubble_display(full, &[shot..shot + 4]);
        assert_eq!(kept, full);
        let spoken = full.find("view").unwrap();
        let stripped = bubble_display(full, &[spoken..spoken + 4]);
        assert_eq!(stripped, "Why does the public view.");
        let inline = "See <!-- [book Ch 1] --> inline.\nMore.";
        assert_eq!(bubble_display(inline, &[]), inline);
    }

    #[test]
    fn chips_shorten_book_and_keep_leading_shot_ids() {
        let full =
            "Line.\n<!-- [book Ch 0, Elite Obscuration] -->\n<!-- SHOT: G12 G17 manimgx cone -->";
        let chips = script_chips(full);
        assert_eq!(chips.book_short.as_deref(), Some("§ Ch 0"));
        assert_eq!(chips.book_full.as_deref(), Some("Ch 0, Elite Obscuration"));
        assert_eq!(chips.shot_chip.as_deref(), Some("▣ G12 G17"));
        assert_eq!(chips.shot_full.as_deref(), Some("G12 G17 manimgx cone"));
        assert!(script_chips("No comments.").book_short.is_none());
        assert_eq!(initials("Lee Atwater"), "LA");
        assert_eq!(initials("King"), "KI");
    }

    #[test]
    fn dominant_speaker_bubble_sits_on_the_right() {
        assert_eq!(dominant_speaker(&[1, 4, 4]), 1);
        assert_eq!(dominant_speaker(&[9, 2]), 0);
        assert_eq!(dominant_speaker(&[]), 0);
        let width = chat_bubble_width(800.0);
        assert!(width <= 800.0);
        assert!(width + t::CHAT_SIDE_INSET + t::CHAT_AVATAR <= 800.0);
        let left = bubble_left(0.0, 800.0, width, false);
        let right = bubble_left(0.0, 800.0, width, true);
        assert!(right > left);
        assert!(left >= 0.0);
        assert!(right + width <= 800.0);
        let narrow = chat_bubble_width(160.0);
        assert!(narrow <= 160.0);
        assert!(narrow.is_finite());
        let edge = bubble_left(0.0, 160.0, narrow, true);
        assert!(edge >= 0.0);
        assert!(edge + narrow <= 160.0);
    }

    #[test]
    fn condense_heard_collapses_loops_and_caps_length() {
        let loop_text = format!(
            "this narration uses an ai voice {} {} the end",
            "Oh ".repeat(40).trim(),
            "Five ".repeat(50).trim()
        );
        assert_eq!(
            condense_heard(&loop_text),
            "this narration uses an ai voice Oh ×40 Five ×50 the end"
        );
        assert_eq!(condense_heard("one two two three"), "one two two three");
        let varied: String = (0..100).map(|n| format!("w{n} ")).collect();
        let out = condense_heard(&varied);
        assert!(out.ends_with(" …"));
        assert!(out.chars().count() <= HEARD_MAX_CHARS + 2);
    }

    #[test]
    fn heard_field_takes_typing_then_saves_on_enter() {
        let ctx = egui::Context::default();
        let mut draft = crate::human_verdicts::Draft {
            turn: 0,
            text: "one".into(),
            in_card: false,
            focus: true,
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events: Vec<egui::Event>, draft: &mut crate::human_verdicts::Draft| {
            let mut result = None;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| result = heard_field(ui, "test", draft));
            output.textures_delta.clear();
            result
        };
        assert_eq!(frame(vec![], &mut draft), None);
        assert_eq!(frame(vec![], &mut draft), None);
        assert_eq!(
            frame(vec![egui::Event::Text(" two".into())], &mut draft),
            None
        );
        assert!(draft.text.contains("two"), "{}", draft.text);
        assert_eq!(frame(vec![key(egui::Key::Enter)], &mut draft), Some(true));
    }
}
