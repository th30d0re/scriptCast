//! Design tokens from the offline snapshot; all visual constants live here.
use eframe::egui::{self, Color32, FontFamily, FontId, RichText};
use serde::{Deserialize, Serialize};
use std::sync::{LazyLock, RwLock};

pub const FONT_SCALE: f32 = 1.0;
/// Runtime text scale is clamped to this inclusive range (85%–130%).
pub const TEXT_SCALE_MIN: f32 = 0.85;
pub const TEXT_SCALE_MAX: f32 = 1.3;
const GRAPHITE_WINDOW: Color32 = Color32::from_rgb(23, 25, 28);
const GRAPHITE_SURFACE: Color32 = Color32::from_rgb(30, 32, 36);
const GRAPHITE_RAISED: Color32 = Color32::from_rgb(39, 42, 47);
const GRAPHITE_CONTROL: Color32 = Color32::from_rgb(48, 52, 58);
const GRAPHITE_SEGMENT: Color32 = Color32::from_rgb(44, 48, 55);
const GRAPHITE_ANNOTATION: Color32 = Color32::from_rgb(34, 38, 45);
const GRAPHITE_SELECTED: Color32 = Color32::from_rgb(42, 59, 86);
const GRAPHITE_DANGER_ROW: Color32 = Color32::from_rgb(44, 34, 39);
const GRAPHITE_DANGER: Color32 = Color32::from_rgb(64, 40, 45);
const GRAPHITE_SCRIM: Color32 = Color32::from_rgba_unmultiplied_const(16, 18, 22, 201);
const GRAPHITE_BORDER: Color32 = Color32::from_rgb(54, 58, 65);
const GRAPHITE_TEXT: Color32 = Color32::from_rgb(237, 240, 244);
const GRAPHITE_MUTED: Color32 = Color32::from_rgb(164, 171, 182);
const GRAPHITE_SUBTLE: Color32 = Color32::from_rgb(113, 121, 133);
/// Default accent; live colour is [`accent()`] / [`Appearance`].
pub const ACCENT: Color32 = Color32::from_rgb(140, 175, 243);
const GRAPHITE_PASSED: Color32 = Color32::from_rgb(154, 190, 176);
const GRAPHITE_WARNING: Color32 = Color32::from_rgb(212, 176, 112);
const GRAPHITE_FAILED: Color32 = Color32::from_rgb(240, 130, 135);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeChoice {
    #[default]
    Oled,
    Graphite,
}

#[derive(Clone, Copy)]
struct Palette {
    window: Color32,
    surface: Color32,
    raised: Color32,
    control: Color32,
    segment: Color32,
    annotation: Color32,
    selected: Color32,
    danger_row: Color32,
    danger: Color32,
    scrim: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    subtle: Color32,
    passed: Color32,
    warning: Color32,
    failed: Color32,
    note: Color32,
}

const GRAPHITE: Palette = Palette {
    window: GRAPHITE_WINDOW,
    surface: GRAPHITE_SURFACE,
    raised: GRAPHITE_RAISED,
    control: GRAPHITE_CONTROL,
    segment: GRAPHITE_SEGMENT,
    annotation: GRAPHITE_ANNOTATION,
    selected: GRAPHITE_SELECTED,
    danger_row: GRAPHITE_DANGER_ROW,
    danger: GRAPHITE_DANGER,
    scrim: GRAPHITE_SCRIM,
    border: GRAPHITE_BORDER,
    text: GRAPHITE_TEXT,
    muted: GRAPHITE_MUTED,
    subtle: GRAPHITE_SUBTLE,
    passed: GRAPHITE_PASSED,
    warning: GRAPHITE_WARNING,
    failed: GRAPHITE_FAILED,
    note: Color32::from_rgb(232, 196, 106),
};

const OLED: Palette = Palette {
    window: Color32::from_rgb(0, 0, 0),
    surface: Color32::from_rgb(9, 9, 11),
    raised: Color32::from_rgb(16, 16, 19),
    control: Color32::from_rgb(22, 22, 26),
    segment: Color32::from_rgb(16, 16, 19),
    annotation: Color32::from_rgb(9, 9, 11),
    selected: Color32::from_rgb(15, 26, 48),
    danger_row: Color32::from_rgb(34, 18, 22),
    danger: Color32::from_rgb(50, 24, 29),
    scrim: Color32::from_rgba_unmultiplied_const(0, 0, 0, 220),
    border: Color32::from_rgb(28, 28, 33),
    text: Color32::from_rgb(230, 230, 233),
    muted: Color32::from_rgb(154, 154, 164),
    subtle: Color32::from_rgb(118, 118, 128),
    passed: Color32::from_rgb(127, 184, 160),
    warning: Color32::from_rgb(212, 176, 112),
    failed: Color32::from_rgb(240, 130, 135),
    note: Color32::from_rgb(232, 196, 106),
};

// `pair.rs` is intentionally frozen in this worktree. These compatibility
// constants keep that isolated modal on the default OLED palette.
pub const BG_SCRIM: Color32 = OLED.scrim;
pub const TEXT_PRIMARY: Color32 = OLED.text;
pub const TEXT_MUTED: Color32 = OLED.muted;
pub const STATUS_FAILED: Color32 = OLED.failed;
/// Default speaker palette; live colours are [`speaker_colour`] / [`Appearance`].
pub const SPEAKER: [Color32; 4] = [
    Color32::from_rgb(147, 177, 213),
    Color32::from_rgb(178, 160, 201),
    Color32::from_rgb(146, 183, 170),
    Color32::from_rgb(197, 178, 141),
];

/// User-tunable colours and text size; persisted in preferences.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Appearance {
    #[serde(default)]
    pub theme: ThemeChoice,
    pub accent: [u8; 3],
    pub speakers: [[u8; 3]; 4],
    pub text_scale: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Oled,
            accent: [ACCENT.r(), ACCENT.g(), ACCENT.b()],
            speakers: [
                [SPEAKER[0].r(), SPEAKER[0].g(), SPEAKER[0].b()],
                [SPEAKER[1].r(), SPEAKER[1].g(), SPEAKER[1].b()],
                [SPEAKER[2].r(), SPEAKER[2].g(), SPEAKER[2].b()],
                [SPEAKER[3].r(), SPEAKER[3].g(), SPEAKER[3].b()],
            ],
            text_scale: 1.0,
        }
    }
}

impl Appearance {
    /// Clamp `text_scale` into [`TEXT_SCALE_MIN`]..=[`TEXT_SCALE_MAX`].
    pub fn clamped(mut self) -> Self {
        self.text_scale = self.text_scale.clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX);
        self
    }
}

static APPEARANCE: LazyLock<RwLock<Appearance>> =
    LazyLock::new(|| RwLock::new(Appearance::default()));

pub fn appearance() -> Appearance {
    *APPEARANCE
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn set_appearance(ctx: &egui::Context, a: Appearance) {
    let a = a.clamped();
    *APPEARANCE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = a;
    apply_style(ctx);
    ctx.request_repaint();
}

pub fn accent() -> Color32 {
    let [r, g, b] = appearance().accent;
    Color32::from_rgb(r, g, b)
}

fn palette() -> Palette {
    match appearance().theme {
        ThemeChoice::Oled => OLED,
        ThemeChoice::Graphite => GRAPHITE,
    }
}

pub fn bg_window() -> Color32 {
    palette().window
}
pub fn bg_surface() -> Color32 {
    palette().surface
}
pub fn bg_raised() -> Color32 {
    palette().raised
}
pub fn bg_control() -> Color32 {
    palette().control
}
pub fn bg_segment() -> Color32 {
    palette().segment
}
pub fn bg_annotation() -> Color32 {
    palette().annotation
}
pub fn bg_selected() -> Color32 {
    palette().selected
}
pub fn bg_danger_row() -> Color32 {
    palette().danger_row
}
/// Pending human review: warm enough to scan, dark enough for OLED body text.
pub fn bg_review_row() -> Color32 {
    bg_raised().lerp_to_gamma(status_warning(), 0.22)
}
pub fn bg_danger() -> Color32 {
    palette().danger
}
pub fn bg_scrim() -> Color32 {
    palette().scrim
}
pub fn border_default() -> Color32 {
    palette().border
}
pub fn text_primary() -> Color32 {
    palette().text
}
pub fn text_muted() -> Color32 {
    palette().muted
}
pub fn text_subtle() -> Color32 {
    palette().subtle
}
pub fn text_audio_clip() -> Color32 {
    palette().muted
}
pub fn bg_audio_clip_badge() -> Color32 {
    palette().segment
}
/// The word being spoken: the accent, lifted toward white so it reads on dark surfaces.
pub fn read_along_word() -> Color32 {
    accent().lerp_to_gamma(Color32::WHITE, 0.3)
}
pub fn on_accent() -> Color32 {
    Color32::from_rgb(21, 28, 41)
}
pub fn status_passed() -> Color32 {
    palette().passed
}
pub fn status_warning() -> Color32 {
    palette().warning
}
pub fn status_failed() -> Color32 {
    palette().failed
}
pub fn note() -> Color32 {
    palette().note
}
pub fn on_danger() -> Color32 {
    Color32::from_rgb(255, 252, 250)
}
pub fn danger_pill() -> Color32 {
    Color32::from_rgb(196, 72, 82)
}

fn colour_from_rgb(rgb: [u8; 3]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}
pub const OPACITY_DISABLED: f32 = 0.45;
pub const OPACITY_OVERVIEW_SECTION_OUTSIDE_VISIBLE_RANGE: f32 = 0.48;
pub const RADIUS_OVERVIEW_SECTION: f32 = 1.0;
pub const RADIUS_SEGMENT: f32 = 2.0;
pub const RADIUS_SEEK_TRACK: f32 = 2.0;
pub const RADIUS_WAVE_VIEWPORT: f32 = 3.0;
pub const RADIUS_AUDIO_CLIP_BADGE: f32 = 4.0;
pub const RADIUS_CONTROL: f32 = 5.0;
pub const RADIUS_WINDOW: f32 = 8.0;
pub const RADIUS_CARD: f32 = 8.0;
pub const RADIUS_DIALOG: f32 = 12.0;
pub const TITLE_BAR_HEIGHT: f32 = 38.0;
pub const EPISODE_HEADER_HEIGHT: f32 = 76.0;
pub const TIMELINE_HEIGHT: f32 = 188.0;
pub const DOCK_TIMELINE_HEIGHT: f32 = 136.0;
pub const DOCK_OVERVIEW_HEIGHT: f32 = 10.0;
pub const DOCK_WAVE_HEIGHT: f32 = 66.0;
pub const TIMELINE_MIN: f32 = 140.0;
/// Timeline may grow to this fraction of the workspace height.
pub const TIMELINE_MAX_FRACTION: f32 = 0.7;
pub const TIMELINE_OVERVIEW_HEIGHT: f32 = 17.0;
pub const TIMELINE_VISIBLE_RANGE_HEIGHT: f32 = 21.0;
pub const TIMELINE_RULER_HEIGHT: f32 = 18.0;
pub const TIMELINE_LANE_HEIGHT: f32 = 20.0;
/// Cap when the timeline is tall: extra space spreads across lanes up to this.
pub const TIMELINE_LANE_MAX: f32 = 48.0;
pub const TIMELINE_LANE_GAP: f32 = 4.0;
pub const TIMELINE_LANE_LABEL_WIDTH: f32 = 66.0;
pub const TIMELINE_LANES_TO_LABEL_GAP: f32 = 12.0;
pub const TIMELINE_RULER_LEFT_PAD: f32 = 80.0;
/// Drag hit thickness for pane splitters (centred on the boundary).
pub const SPLITTER_HIT: f32 = 6.0;
pub const WAVE_BAR: f32 = 1.5;
pub const WAVE_GAP: f32 = 1.5;
pub const WAVE_MIN: f32 = 1.0;
pub const WAVE_VIEWPORT_HEIGHT: f32 = 36.0;
pub const WAVE_VIEWPORT_SECONDS: f32 = 6.0;
pub const WAVE_VIEWPORT_FILL: f32 = 0.8;
pub const WAVE_FADE: f32 = 32.0;
pub const WAVE_PLAYHEAD: f32 = 2.0;
pub const FIND_GOLD: Color32 = Color32::from_rgb(218, 181, 108);
pub const FIND_CURRENT: Color32 = Color32::from_rgb(88, 72, 41);
pub const FIND_FIELD_WIDTH: f32 = 190.0;
pub const FIND_BAR_HEIGHT: f32 = 42.0;
pub const REPLACE_BAR_HEIGHT: f32 = 76.0;
pub const FILTER_BAR_HEIGHT: f32 = 42.0;
pub const SEARCH_WIDTH: f32 = 270.0;
pub const EDITOR_MIN_HEIGHT: f32 = 120.0;
pub const EDITOR_MAX_HEIGHT: f32 = 240.0;
pub const EDITOR_CHROME_HEIGHT: f32 = 220.0;
pub const EDITOR_ROW_CHROME: f32 = 200.0;
pub const EDITOR_BANNER_HEIGHT: f32 = 52.0;
pub const SEARCH_HEIGHT: f32 = 27.0;
pub const TABLE_HEADER_HEIGHT: f32 = 30.0;
pub const TABLE_ROW_HEIGHT: f32 = 28.0;
pub const TABLE_ROW_HEIGHT_2: f32 = 52.0;
pub const INLINE_BUTTON_HEIGHT: f32 = 24.0;
/// Space between the inline editor's buttons and the next table row.
pub const INLINE_EDITOR_BOTTOM_MARGIN: f32 = 10.0;
pub const TABLE_COL_TURN: f32 = 44.0;
pub const TABLE_COL_TIME: f32 = 92.0;
pub const TABLE_COL_SPEAKER: f32 = 82.0;
pub const TABLE_COL_DURATION: f32 = 60.0;
pub const TABLE_COL_VERIFICATION: f32 = 106.0;
pub const TABLE_COL_GAP: f32 = 12.0;
/// Slim episode header (logo, name, stats, text buttons on one line).
pub const HEADER_SLIM_HEIGHT: f32 = 40.0;
pub const CHAT_BUBBLE_RADIUS: f32 = 12.0;
/// Bubble width as a fraction of the transcript column.
pub const CHAT_BUBBLE_MAX_FRACTION: f32 = 0.78;
pub const CHAT_BUBBLE_MIN: f32 = 220.0;
pub const CHAT_BUBBLE_PAD_X: f32 = 12.0;
pub const CHAT_BUBBLE_PAD_Y: f32 = 16.0;
pub const CHAT_AVATAR: f32 = 26.0;
pub const CHAT_AVATAR_GAP: f32 = 8.0;
/// Speaker-colour disc behind initials.
pub const CHAT_AVATAR_FILL: f32 = 0.22;
pub const CHAT_ROW_GAP: f32 = 18.0;
pub const CHAT_NAME_GAP: f32 = 16.0;
pub const CHAT_SIDE_INSET: f32 = 12.0;
pub const CHAT_CHIP_PAD_X: f32 = 6.0;
pub const CHAT_CHIP_PAD_Y: f32 = 2.0;
pub const CHAT_CHIP_RADIUS: f32 = 4.0;
pub const CHAT_ACTION: f32 = 22.0;
pub const CHAT_FOOTER_HEIGHT: f32 = 26.0;
/// Regenerate icon at the end of a stale turn's footer.
pub const CHAT_FOOTER_ICON: f32 = 16.0;
pub const CHAT_DASH: f32 = 4.0;
pub const CHAT_SELECT_STROKE: f32 = 1.5;
/// Left review column (picture + selected-turn card) as a fraction of the row.
pub const REVIEW_LEFT_FRACTION: f32 = 0.56;
pub const REVIEW_LEFT_MIN: f32 = 300.0;
pub const REVIEW_RIGHT_MIN: f32 = 220.0;
pub const TAB_BAR_HEIGHT: f32 = 32.0;
pub const FILTER_COMPACT_HEIGHT: f32 = 34.0;
/// Playback bar space needed to show the device menu and auto-advance inline.
pub const PLAYBACK_OPTIONS_FULL_WIDTH: f32 = 720.0;
pub const INSPECTOR_WIDTH_SELECTED_TURN: f32 = 376.0;
pub const INSPECTOR_WIDTH_VERIFICATION: f32 = 436.0;
pub const INSPECTOR_WIDTH_JOB_RUNNER: f32 = 510.0;
pub const INSPECTOR_MIN: f32 = 320.0;
/// Inspector may grow to this fraction of the review row width.
pub const INSPECTOR_MAX_FRACTION: f32 = 0.6;
pub const INSPECTOR_HEADING_HEIGHT: f32 = 39.0;
pub const PLAYBACK_BAR_HEIGHT: f32 = 64.0;
/// Audio strip above the playback bar in discrepancy review (Figma 48:3588).
pub const AUDIO_STRIP_HEIGHT: f32 = 52.0;
/// Right column width for "Why did this turn fail?".
pub const DISCREPANCY_DECISION_WIDTH: f32 = 320.0;
pub const PLAYBACK_CURRENT_AUDIO_WIDTH: f32 = 226.0;
pub const SEEK_TRACK_HEIGHT: f32 = 4.0;
pub const PROGRESS_HEIGHT: f32 = 3.0;
pub const STATUS_BAR_HEIGHT: f32 = 26.0;
pub const BUTTON_HEIGHT: f32 = 30.0;
pub const CLI_POPOVER_WIDTH: f32 = 360.0;
pub const SETTINGS_WIDTH: f32 = 460.0;
pub const BUTTON_PAD_X: f32 = 11.0;
pub const BUTTON_ICON: f32 = 16.0;
pub const BUTTON_ICON_GAP: f32 = 7.0;
pub const DIALOG_WIDTH: f32 = 540.0;
pub const DIALOG_PADDING: f32 = 24.0;
pub const STATE_CARD_WIDTH: f32 = 680.0;
pub const SPACE_2: f32 = 2.0;
pub const SPACE_4: f32 = 4.0;
pub const SPACE_5: f32 = 5.0;
pub const SPACE_6: f32 = 6.0;
pub const SPACE_7: f32 = 7.0;
pub const SPACE_8: f32 = 8.0;
pub const SPACE_9: f32 = 9.0;
pub const SPACE_10: f32 = 10.0;
pub const SPACE_11: f32 = 11.0;
pub const SPACE_12: f32 = 12.0;
pub const SPACE_14: f32 = 14.0;
pub const SPACE_16: f32 = 16.0;
pub const SPACE_18: f32 = 18.0;
pub const SPACE_20: f32 = 20.0;
pub const SPACE_22: f32 = 22.0;
pub const TEXT_9: f32 = 9.0;
pub const TEXT_10: f32 = 10.0;
pub const TEXT_11: f32 = 11.0;
pub const TEXT_12: f32 = 12.0;
pub const TEXT_13: f32 = 13.0;
pub const TEXT_14: f32 = 14.0;
pub const TEXT_15: f32 = 15.0;
pub const TEXT_18: f32 = 18.0;
pub const TEXT_20: f32 = 20.0;
pub const TEXT_22: f32 = 22.0;
pub const TEXT_30: f32 = 30.0;
pub const BRAND: f32 = 18.0;
pub const EPISODE_NAME: f32 = 15.0;
pub const HERO_TITLE: f32 = 30.0;
pub const DIALOG_TITLE: f32 = 20.0;
pub const STATE_TITLE: f32 = 18.0;
pub const SECTION_TITLE: f32 = 12.0;
pub const BUTTON: f32 = 12.0;
pub const BODY: f32 = 12.0;
pub const READ_ALONG_TEXT: f32 = 13.0;
pub const READ_ALONG_RADIUS: f32 = 3.0;
pub const READ_ALONG_PAD_X: f32 = 6.0;
pub const READ_ALONG_PAD_Y: f32 = 2.0;
/// "not heard" label inside a danger pill (design ~9 px).
pub const NOT_HEARD_LABEL: f32 = TEXT_9;
/// Soft character budget for the inline "N words not heard: …" line.
pub const NOT_HEARD_SUMMARY_MAX: usize = 72;
/// Vertical pad inside the audio-clip badge (Figma 48:139).
pub const AUDIO_CLIP_BADGE_PAD: f32 = 7.0;
/// Space above and below the Audio clip badge, so it clears the surrounding text.
pub const AUDIO_CLIP_BADGE_MARGIN: f32 = 6.0;
/// Gap between the file-audio icon and "Audio clip" label.
pub const AUDIO_CLIP_BADGE_GAP: f32 = 6.0;
/// File-audio icon size inside the badge.
pub const AUDIO_CLIP_ICON: f32 = 13.0;
pub const SECONDARY: f32 = 11.0;
pub const CAPTION: f32 = 10.0;
pub const FIELD_LABEL: f32 = 10.0;
pub const SPEAKER_LABEL: f32 = 12.0;
pub const NUMERIC: f32 = 11.0;
pub const SEGMENT_LABEL: f32 = 9.0;
pub const LOG_LINE: f32 = 11.0;
pub const RULER_TICK: f32 = 10.0;
pub const BORDER: f32 = 1.0;
pub const WINDOW_SIZE: [f32; 2] = [1440.0, 900.0];
// Supplemental dimensions explicitly specified in DESIGN.md / screen 01 TSX.
pub const WINDOW_MIN: [f32; 2] = [1024.0, 640.0];
pub const EMPTY_LEFT: f32 = 410.0;
pub const EMPTY_RIGHT: f32 = 386.0;
pub const EMPTY_GAP: f32 = 64.0;
pub const EMPTY_DIVIDER: f32 = 350.0;
pub const HERO_ICON: f32 = 42.0;
pub fn icon(name: &str) -> egui::ImageSource<'static> {
    match name {
        "audio-lines-22-accent" => {
            egui::include_image!("../design/assets/icons/audio-lines-22-accent.svg")
        }
        "circle-alert-22-danger" => {
            egui::include_image!("../design/assets/icons/circle-alert-22-danger.svg")
        }
        "folder-open-16-on-accent" => {
            egui::include_image!("../design/assets/icons/folder-open-16-on-accent.svg")
        }
        "folder-open-16-text" => {
            egui::include_image!("../design/assets/icons/folder-open-16-text.svg")
        }
        "folder-open-22-accent" => {
            egui::include_image!("../design/assets/icons/folder-open-22-accent.svg")
        }
        "folder-open-42-accent" => {
            egui::include_image!("../design/assets/icons/folder-open-42-accent.svg")
        }
        "file-audio-13-text" => {
            egui::include_image!("../design/assets/icons/file-audio-13-text.svg")
        }
        "headphones-22-accent" => {
            egui::include_image!("../design/assets/icons/headphones-22-accent.svg")
        }
        "list-15-text-muted" => {
            egui::include_image!("../design/assets/icons/list-15-text-muted.svg")
        }
        "loader-circle-12-accent" => {
            egui::include_image!("../design/assets/icons/loader-circle-12-accent.svg")
        }
        "loader-circle-22-accent" => {
            egui::include_image!("../design/assets/icons/loader-circle-22-accent.svg")
        }
        "pause-16-on-accent" => {
            egui::include_image!("../design/assets/icons/pause-16-on-accent.svg")
        }
        "play-16-on-accent" => egui::include_image!("../design/assets/icons/play-16-on-accent.svg"),
        "rotate-cw-16-text" => egui::include_image!("../design/assets/icons/rotate-cw-16-text.svg"),
        "circle-alert-14-danger" => {
            egui::include_image!("../design/assets/icons/circle-alert-14-danger.svg")
        }
        "settings-16-text" => egui::include_image!("../design/assets/icons/settings-16-text.svg"),
        "search-14-text-muted" => {
            egui::include_image!("../design/assets/icons/search-14-text-muted.svg")
        }
        "shield-check-26-accent" => {
            egui::include_image!("../design/assets/icons/shield-check-26-accent.svg")
        }
        "skip-back-16-text" => egui::include_image!("../design/assets/icons/skip-back-16-text.svg"),
        "skip-forward-16-text" => {
            egui::include_image!("../design/assets/icons/skip-forward-16-text.svg")
        }
        "square-16-text" => egui::include_image!("../design/assets/icons/square-16-text.svg"),
        "terminal-22-danger" => {
            egui::include_image!("../design/assets/icons/terminal-22-danger.svg")
        }
        "triangle-alert-16-danger" => {
            egui::include_image!("../design/assets/icons/triangle-alert-16-danger.svg")
        }
        "unplug-22-accent" => egui::include_image!("../design/assets/icons/unplug-22-accent.svg"),
        "volume-x-22-danger" => {
            egui::include_image!("../design/assets/icons/volume-x-22-danger.svg")
        }
        "window-controls-49-text-subtle" => {
            egui::include_image!("../design/assets/icons/window-controls-49-text-subtle.svg")
        }
        _ => panic!("unknown embedded icon: {name}"),
    }
}

/// Speaker colour from a concrete appearance (pure; safe for parallel tests).
pub fn speaker_colour_for(a: &Appearance, i: usize) -> Color32 {
    colour_from_rgb(a.speakers[i % a.speakers.len()])
}

pub fn speaker_colour(i: usize) -> Color32 {
    speaker_colour_for(&appearance(), i)
}

fn text_scale() -> f32 {
    appearance()
        .text_scale
        .clamp(TEXT_SCALE_MIN, TEXT_SCALE_MAX)
}

pub fn font(size: f32) -> FontId {
    FontId::new(size * FONT_SCALE * text_scale(), FontFamily::Proportional)
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size * FONT_SCALE * text_scale(), FontFamily::Monospace)
}
pub fn bold(size: f32) -> FontId {
    FontId::new(
        size * FONT_SCALE * text_scale(),
        FontFamily::Name("OpenDyslexic Bold".into()),
    )
}
pub fn text(value: impl Into<String>, size: f32, colour: Color32) -> RichText {
    RichText::new(value).font(font(size)).color(colour)
}
pub fn heading(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value).font(bold(size)).color(text_primary())
}
pub fn field_label(ui: &mut egui::Ui, value: &str) -> egui::Response {
    ui.label(
        RichText::new(value.to_uppercase())
            .font(bold(FIELD_LABEL))
            .color(text_muted()),
    )
}

/// Upper bound for text-sized boxes (lane labels, table columns) so one long
/// name cannot eat the layout.
pub const TEXT_WIDTH_CAP: f32 = 200.0;

/// Width of `value` laid out on a single line in `font`.
pub fn text_width(ui: &egui::Ui, value: impl Into<String>, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(value.into(), font, text_muted())
        .size()
        .x
}
/// Height of `value` wrapped to `wrap_width` in `font`.
pub fn wrapped_height(ui: &egui::Ui, value: &str, font: FontId, wrap_width: f32) -> f32 {
    ui.painter()
        .layout(value.to_string(), font, text_muted(), wrap_width)
        .size()
        .y
}
/// Height of a single line of `font`.
pub fn line_height(ui: &egui::Ui, font: FontId) -> f32 {
    ui.painter().fonts_mut(|f| f.row_height(&font))
}
/// `measured` with the design token as floor and [`TEXT_WIDTH_CAP`] as ceiling.
pub fn fit_text_width(measured: f32, min: f32) -> f32 {
    measured.clamp(min, TEXT_WIDTH_CAP)
}

pub fn apply(ctx: &egui::Context) {
    // No default-font fallback: failure to load an embedded font is a test failure.
    // OpenDyslexic 3 is the face; OpenDyslexic 0.99 stays registered behind it
    // (and behind the mono face) only for symbols OpenDyslexic 3 lacks:
    // arrows, check mark, bullet, ▶.
    //
    // egui centres a row on the font's ascent/descent box. These faces reserve
    // far more space above the letters than below (OpenDyslexic 3: ascent 1556,
    // descent 426), so text sits visibly low next to icons. Each offset moves
    // the glyphs so the midpoint of cap height and x-height lands on the box
    // centre, measured from the 'H' and 'x' outlines of each file.
    let mut fonts = egui::FontDefinitions::empty();
    for (name, bytes, y_offset_factor) in [
        (
            "OpenDyslexic3",
            include_bytes!("../assets/fonts/OpenDyslexic3-Regular.ttf").as_slice(),
            -0.213,
        ),
        (
            "OpenDyslexic3 Bold",
            include_bytes!("../assets/fonts/OpenDyslexic3-Bold.ttf").as_slice(),
            -0.213,
        ),
        (
            "OpenDyslexic",
            include_bytes!("../assets/fonts/OpenDyslexic-Regular.otf").as_slice(),
            -0.038,
        ),
        (
            "OpenDyslexic Bold",
            include_bytes!("../assets/fonts/OpenDyslexic-Bold.otf").as_slice(),
            -0.038,
        ),
        (
            "OpenDyslexicMono",
            include_bytes!("../assets/fonts/OpenDyslexicMono-Regular.otf").as_slice(),
            -0.056,
        ),
    ] {
        let tweak = egui::FontTweak {
            y_offset_factor,
            ..Default::default()
        };
        fonts.font_data.insert(
            name.into(),
            egui::FontData::from_static(bytes).tweak(tweak).into(),
        );
    }
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["OpenDyslexic3".into(), "OpenDyslexic".into()],
    );
    fonts.families.insert(
        FontFamily::Monospace,
        vec!["OpenDyslexicMono".into(), "OpenDyslexic".into()],
    );
    fonts.families.insert(
        FontFamily::Name("OpenDyslexic Bold".into()),
        vec!["OpenDyslexic3 Bold".into(), "OpenDyslexic Bold".into()],
    );
    ctx.set_fonts(fonts);
    apply_style(ctx);
    egui_extras::install_image_loaders(ctx);
}

/// Visuals and text styles only. Cheap enough to run on every Settings change
/// (a colour-picker drag changes the appearance each frame); fonts stay installed.
fn apply_style(ctx: &egui::Context) {
    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    // A steady caret: blinking repaints every frame while an editor has focus,
    // which keeps the app busy (and never lets a capture settle).
    style.visuals.text_cursor.blink = false;
    style.animation_time = 0.0;
    style.scroll_animation = egui::style::ScrollAnimation::none();
    style.visuals.panel_fill = bg_window();
    style.visuals.window_fill = bg_surface();
    style.visuals.extreme_bg_color = bg_window();
    style.visuals.faint_bg_color = bg_surface();
    style.visuals.override_text_color = Some(text_primary());
    style.visuals.selection.bg_fill = bg_selected();
    style.visuals.selection.stroke = egui::Stroke::new(BORDER, accent());
    style.visuals.window_stroke = egui::Stroke::new(BORDER, border_default());
    style.visuals.window_corner_radius = egui::CornerRadius::same(RADIUS_WINDOW as u8);
    style.visuals.disabled_alpha = OPACITY_DISABLED;
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.noninteractive,
    ] {
        widget.bg_fill = bg_control();
        widget.weak_bg_fill = bg_control();
        widget.bg_stroke = egui::Stroke::new(BORDER, border_default());
        widget.fg_stroke = egui::Stroke::new(BORDER, text_primary());
        widget.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL as u8);
    }
    style.visuals.widgets.hovered.bg_stroke.color = accent();
    style.visuals.widgets.active.bg_fill = bg_selected();
    style.spacing.item_spacing = egui::vec2(SPACE_8, SPACE_6);
    style.spacing.button_padding = egui::vec2(BUTTON_PAD_X, 0.0);
    style.spacing.interact_size.y = BUTTON_HEIGHT;
    style.text_styles = [
        (egui::TextStyle::Body, font(BODY)),
        (egui::TextStyle::Button, bold(BUTTON)),
        (egui::TextStyle::Small, font(SECONDARY)),
        (egui::TextStyle::Heading, bold(STATE_TITLE)),
        (egui::TextStyle::Monospace, mono(NUMERIC)),
    ]
    .into();
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn primary_button(
    ui: &mut egui::Ui,
    label: &str,
    icon_name: Option<&str>,
    enabled: bool,
) -> egui::Response {
    button(ui, label, icon_name, enabled, true)
}
pub fn secondary_button(
    ui: &mut egui::Ui,
    label: &str,
    icon_name: Option<&str>,
    enabled: bool,
) -> egui::Response {
    button(ui, label, icon_name, enabled, false)
}
/// A square secondary button showing only an icon; callers add a tooltip.
pub fn icon_button(ui: &mut egui::Ui, icon_name: &str, enabled: bool) -> egui::Response {
    ui.scope(|ui| {
        // Padding that centres the icon in a BUTTON_HEIGHT square.
        ui.spacing_mut().button_padding = egui::Vec2::splat((BUTTON_HEIGHT - BUTTON_ICON) / 2.0);
        ui.add_enabled(
            enabled,
            egui::Button::image(
                egui::Image::new(icon(icon_name)).fit_to_exact_size(egui::Vec2::splat(BUTTON_ICON)),
            )
            .fill(bg_control())
            .stroke(egui::Stroke::new(BORDER, border_default()))
            .corner_radius(RADIUS_CONTROL as u8)
            .min_size(egui::Vec2::splat(BUTTON_HEIGHT)),
        )
    })
    .inner
}
fn button(
    ui: &mut egui::Ui,
    label: &str,
    icon_name: Option<&str>,
    enabled: bool,
    primary: bool,
) -> egui::Response {
    let text = RichText::new(label).font(bold(BUTTON)).color(if primary {
        on_accent()
    } else {
        text_primary()
    });
    let button = if let Some(name) = icon_name {
        egui::Button::new((
            egui::Image::new(icon(name)).fit_to_exact_size(egui::Vec2::splat(BUTTON_ICON)),
            text,
        ))
    } else {
        egui::Button::new(text)
    };
    ui.add_enabled(
        enabled,
        button
            .gap(BUTTON_ICON_GAP)
            .wrap_mode(egui::TextWrapMode::Extend)
            .fill(if primary { accent() } else { bg_control() })
            .stroke(egui::Stroke::new(BORDER, border_default()))
            .corner_radius(RADIUS_CONTROL as u8)
            .min_size(egui::vec2(0.0, BUTTON_HEIGHT)),
    )
}

pub const JOB_LOG_HEIGHT: f32 = 180.0;
pub const RESTORE_LIST_HEIGHT: f32 = 180.0;
pub const CONFIRM_ICON: f32 = 26.0;

/// The bundled text face lacks Mac modifier glyphs; draw those two symbols directly.
pub fn find_shortcut(ui: &mut egui::Ui, replace: bool) -> egui::Response {
    let label = if replace { "Replace ▸" } else { "Find ·" };
    let face = if replace {
        bold(BUTTON)
    } else {
        font(SECONDARY)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), face, text_muted());
    let letter = ui
        .painter()
        .layout_no_wrap("F".into(), font(CAPTION), text_muted());
    let symbol = CAPTION * FONT_SCALE * text_scale();
    let symbols = if replace { 2.0 } else { 1.0 };
    let width = galley.size().x + SPACE_8 * 2.0 + symbol * symbols + letter.size().x;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, BUTTON_HEIGHT),
        if replace {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    if replace {
        ui.painter().rect(
            rect,
            RADIUS_CONTROL,
            bg_control(),
            egui::Stroke::new(BORDER, border_default()),
            egui::StrokeKind::Inside,
        );
    }
    let x = rect.left() + SPACE_4;
    ui.painter().galley(
        egui::pos2(x, rect.center().y - galley.size().y / 2.0),
        galley.clone(),
        text_muted(),
    );
    let start = egui::pos2(
        x + galley.size().x + SPACE_4,
        rect.center().y - symbol / 2.0,
    );
    let stroke = egui::Stroke::new(BORDER, text_muted());
    let point = |x: f32, y: f32| start + egui::vec2(x * symbol, y * symbol);
    ui.painter().rect_stroke(
        egui::Rect::from_min_max(point(0.25, 0.25), point(0.75, 0.75)),
        0,
        stroke,
        egui::StrokeKind::Inside,
    );
    for (x, y) in [(0.0, 0.0), (0.65, 0.0), (0.0, 0.65), (0.65, 0.65)] {
        ui.painter().rect_stroke(
            egui::Rect::from_min_max(point(x, y), point(x + 0.35, y + 0.35)),
            RADIUS_CONTROL,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    if replace {
        ui.painter().add(egui::Shape::line(
            vec![
                point(1.1, 0.15),
                point(1.35, 0.15),
                point(1.7, 0.85),
                point(1.95, 0.85),
            ],
            stroke,
        ));
        ui.painter()
            .line_segment([point(1.55, 0.15), point(1.95, 0.15)], stroke);
    }
    ui.painter().galley(
        egui::pos2(
            start.x + symbol * symbols + SPACE_4,
            rect.center().y - letter.size().y / 2.0,
        ),
        letter,
        text_muted(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            if replace {
                "Replace · Command Option F"
            } else {
                "Find · Command F"
            },
        )
    });
    response
}

/// Draw a Command-key outline with text in the same fallback used by Find.
pub fn command_hint(ui: &mut egui::Ui, trailing: &str) -> egui::Response {
    let symbol = CAPTION * FONT_SCALE * text_scale();
    let galley = ui
        .painter()
        .layout_no_wrap(trailing.into(), font(CAPTION), text_subtle());
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(symbol + SPACE_4 + galley.size().x, BUTTON_HEIGHT),
        egui::Sense::hover(),
    );
    let start = egui::pos2(rect.left(), rect.center().y - symbol / 2.0);
    let stroke = egui::Stroke::new(BORDER, text_subtle());
    let point = |x: f32, y: f32| start + egui::vec2(x * symbol, y * symbol);
    ui.painter().rect_stroke(
        egui::Rect::from_min_max(point(0.25, 0.25), point(0.75, 0.75)),
        0,
        stroke,
        egui::StrokeKind::Inside,
    );
    for (x, y) in [(0.0, 0.0), (0.65, 0.0), (0.0, 0.65), (0.65, 0.65)] {
        ui.painter().rect_stroke(
            egui::Rect::from_min_max(point(x, y), point(x + 0.35, y + 0.35)),
            RADIUS_CONTROL,
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().galley(
        egui::pos2(
            start.x + symbol + SPACE_4,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        text_subtle(),
    );
    response
}

// Phase J sheets use the same spacing, colours and controls as the workspace.
pub const NEW_EPISODE_WIDTH: f32 = 1060.0;
pub const PIPELINE_WIDTH: f32 = 690.0;
pub const PREVIEW_HEIGHT: f32 = 300.0;
pub const PREVIEW_TURNS_WIDTH: f32 = 710.0;
pub const PREVIEW_SPEAKERS_WIDTH: f32 = 340.0;
/// Content width. With `DIALOG_PADDING` on each side the framed alert is 440.
pub const QUIT_WIDTH: f32 = 392.0;
pub const PATH_CHOOSE_WIDTH: f32 = 80.0;
pub const SWITCH_WIDTH: f32 = 36.0;
pub const SWITCH_HEIGHT: f32 = 20.0;
/// Phase K editor controls and background spans (no expansion into neighbouring glyphs).
pub const TAG_BACKGROUND_EXPANSION: f32 = 0.0;
pub const TAG_FIELD_WIDTH: f32 = 36.0;
pub const TAG_TOOLBAR_HEIGHT: f32 = 36.0;
pub const TIME_FIELD_WIDTH: f32 = 96.0;
pub const CONTEXT_MENU_WIDTH: f32 = 260.0;
pub const EDITOR_BODY_LINES: f32 = 6.0;
/// Inline body editor never collapses below this many lines.
pub const EDITOR_ROW_MIN_LINES: f32 = 3.0;
pub const FAILURE_BANNER_HEIGHT: f32 = 36.0;
pub const NEW_TURN_ROW_HEIGHT: f32 = 420.0;
pub const CLIP_PICKER_WIDTH: f32 = 300.0;
pub const CLIP_PICKER_HEIGHT: f32 = 300.0;

pub const PROJECT_DATA_WIDTH: f32 = 1000.0;
pub const PROJECT_DATA_HEIGHT: f32 = 580.0;
pub const CLIP_MAKER_WIDTH: f32 = 1100.0;
pub const CLIP_MAKER_HEIGHT: f32 = 720.0;
pub const CLIP_MAKER_SPLIT: f32 = 0.56;
pub const PROJECT_PICKER_FRACTION: f32 = 0.24;
pub const PROJECT_VOICES_FRACTION: f32 = 0.3;
pub const PROJECT_CLIPS_FRACTION: f32 = 0.6;
pub const PROJECT_WAVE_HEIGHT: f32 = 96.0;
pub const PROJECT_WAVE_AMPLITUDE: f32 = 0.45;
pub const PROJECT_ROW_HEIGHT: f32 = 44.0;
pub const PROJECT_FOOTER_HEIGHT: f32 = 56.0;
pub const PROJECT_SOURCE_WIDTH: f32 = 220.0;
pub const PROJECT_EPISODE_SPLIT: [f32; 7] = [0.16, 0.16, 0.08, 0.10, 0.16, 0.20, 0.14];
pub const PROJECT_CLIP_SPLIT: [f32; 7] = [0.16, 0.28, 0.10, 0.10, 0.10, 0.16, 0.10];
pub const METER_WIDTH: f32 = 72.0;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_text_width_clamps_between_token_and_cap() {
        assert_eq!(fit_text_width(10.0, TABLE_COL_SPEAKER), TABLE_COL_SPEAKER);
        assert_eq!(fit_text_width(150.0, TABLE_COL_SPEAKER), 150.0);
        assert_eq!(fit_text_width(500.0, TABLE_COL_SPEAKER), TEXT_WIDTH_CAP);
    }

    #[test]
    fn appearance_serde_round_trip() {
        let a = Appearance {
            theme: ThemeChoice::Graphite,
            accent: [10, 20, 30],
            speakers: [[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]],
            text_scale: 1.15,
        };
        let json = serde_json::to_string(&a).unwrap();
        let restored: Appearance = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, a);
    }

    #[test]
    fn theme_persistence_defaults_old_preferences_to_oled() {
        let old = serde_json::json!({
            "accent": [140, 175, 243],
            "speakers": [[1,2,3],[4,5,6],[7,8,9],[10,11,12]],
            "text_scale": 1.0
        });
        let restored: Appearance = serde_json::from_value(old).unwrap();
        assert_eq!(restored.theme, ThemeChoice::Oled);
        let graphite = Appearance {
            theme: ThemeChoice::Graphite,
            ..Appearance::default()
        };
        let restored: Appearance =
            serde_json::from_str(&serde_json::to_string(&graphite).unwrap()).unwrap();
        assert_eq!(restored.theme, ThemeChoice::Graphite);
    }

    #[test]
    fn text_scale_clamps_to_supported_range() {
        assert_eq!(
            Appearance {
                text_scale: 0.5,
                ..Appearance::default()
            }
            .clamped()
            .text_scale,
            TEXT_SCALE_MIN
        );
        assert_eq!(
            Appearance {
                text_scale: 2.0,
                ..Appearance::default()
            }
            .clamped()
            .text_scale,
            TEXT_SCALE_MAX
        );
        assert_eq!(
            Appearance {
                text_scale: 1.0,
                ..Appearance::default()
            }
            .clamped()
            .text_scale,
            1.0
        );
    }

    #[test]
    fn speaker_colour_for_reads_appearance() {
        let mut a = Appearance::default();
        a.speakers[0] = [1, 2, 3];
        a.speakers[1] = [4, 5, 6];
        assert_eq!(speaker_colour_for(&a, 0), Color32::from_rgb(1, 2, 3));
        assert_eq!(speaker_colour_for(&a, 1), Color32::from_rgb(4, 5, 6));
        assert_eq!(speaker_colour_for(&a, 4), Color32::from_rgb(1, 2, 3));
    }
}
