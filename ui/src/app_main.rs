mod capture;
mod dictate;
mod discrepancy_view;
mod editing;
mod find_replace;
mod inspector;
mod installer;
mod jobs;
mod motion;
mod notes;
mod phase_j;
mod phase_k;
mod phase_l;
mod phase_m_ui;
mod phase_n;
mod picture;
mod read_along;
mod settings;
mod table;
mod tag_editor;
mod timeline;
mod view;

use crate::{
    audio::AudioOut,
    cli::ExportCommand,
    daw::{DawEvent, DawTask},
    episode::{Episode, LoadError, VerificationState as V, overview_section_count},
    theme as t,
    waveform::Waveforms,
};
use eframe::egui::{self, Align, Layout, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use inspector::InspectorMode;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct ReviewUndo {
    turn: usize,
    note_ids: Vec<String>,
    until: Instant,
}
use timeline::{NoteMarker, TimelineView};

const STORAGE_KEY: &str = "scriptcast_browser";
const LOAD_NOTICE_DELAY: Duration = Duration::from_millis(150);
/// Repaint cadence while audio is playing. One frame at 60 Hz. The waveforms
/// are a cached strip drawn as a single mesh, so this tick does not rebuild them.
/// Idle playback requests nothing.
const REPLAY_TICK: Duration = Duration::from_millis(16);

// Empty-workspace copy, factored out so the content height measurement in
// `empty_left_height`/`empty_right_height` cannot drift from what is rendered.
const HERO_TITLE_TEXT: &str = "Your episode starts here.";
const HERO_BODY_TEXT: &str = "Open an episode directory containing rendered audio and metadata. \
    scriptCast loads the timeline, speakers, turns, and verification results in one local workspace.";

const DIR_LIST_TITLE: &str = "Expected directory contents";
const DIR_LIST: [&str; 4] = [
    "episode/",
    "  episode_manifest.json",
    "  Samples/Processed/",
    "  TURN_INDEX.csv + stress.json (optional)",
];
const LOCAL_FILES_NOTE: &str = "● Local files  Nothing uploaded. No connection required.";

/// Where the reviewer was in an episode: the selected turn.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Spot {
    turn_id: String,
    turn: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct RecentEpisode {
    id: String,
    path: PathBuf,
    opened: u64,
    turns: usize,
    total_ms: u64,
}
const LIVE_TICK: Duration = Duration::from_secs(1);

/// A background re-read started because files changed.
struct LiveLoad {
    receiver: mpsc::Receiver<Result<Episode, LoadError>>,
    stamp: crate::live_refresh::Stamp,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    /// Folder with scriptCast commands; None (or empty) uses discovery.
    cli_dir: Option<PathBuf>,
    installer_dismissed_version: Option<String>,
    last_episode: Option<PathBuf>,
    recent: Vec<RecentEpisode>,
    recent_projects: Vec<crate::project::RecentProject>,
    /// Play the next visible turn when the current one finishes (screen 03).
    auto_advance: bool,
    #[serde(default = "default_true")]
    gapless: bool,
    #[serde(default = "default_true")]
    read_along: bool,
    /// Output device choice, persisted by name; a gone device falls back to
    /// the default output with a notice.
    output_device: Option<String>,
    /// Timeline pane height; `None` uses `t::TIMELINE_HEIGHT`.
    #[serde(default)]
    timeline_height: Option<f32>,
    /// Inspector pane width for every mode; `None` uses each mode's default.
    #[serde(default)]
    inspector_width: Option<f32>,
    /// Height of the picture block above the selected-turn details.
    #[serde(default)]
    picture_height: Option<f32>,
    /// When true the review table uses the full width (side panel hidden).
    #[serde(default)]
    inspector_hidden: bool,
    /// The selected turn per episode folder, restored when it is opened again.
    #[serde(default)]
    spots: std::collections::BTreeMap<String, Spot>,
    /// Experimental: the AI sidebar on the left. Off until Settings turns it on.
    #[serde(default)]
    show_ai: bool,
    /// Accent, speaker colours, and text scale.
    #[serde(default)]
    appearance: t::Appearance,
    #[serde(default)]
    edit_mode: editing::EditMode,
    /// Whisper only / Ensemble toggle for discrepancy review (Phase H4).
    #[serde(default)]
    discrepancy_mode: crate::discrepancy::ReviewMode,
    #[serde(default)]
    find: crate::find::Options,
    #[serde(default = "default_true")]
    retime_on_open: bool,
    /// YouTube reads the landscape stills. Reel reads the vertical ones. Neither renders.
    #[serde(default = "default_true")]
    picture_youtube: bool,
    /// 1080p previews the run at full HD. 720p is the lighter decode.
    /// A 4K file is never played at 4K.
    #[serde(default)]
    picture_preview: picture::Preview,
    /// CLI agent used by the Notes tab's Send to AI control.
    #[serde(default)]
    notes_agent: crate::agent_send::Agent,
}
fn default_true() -> bool {
    true
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            cli_dir: None,
            installer_dismissed_version: None,
            last_episode: None,
            recent: Vec::new(),
            recent_projects: Vec::new(),
            auto_advance: true,
            gapless: true,
            read_along: true,
            output_device: None,
            timeline_height: None,
            inspector_width: None,
            picture_height: None,
            inspector_hidden: false,
            spots: Default::default(),
            show_ai: false,
            appearance: t::Appearance::default(),
            edit_mode: editing::EditMode::default(),
            discrepancy_mode: crate::discrepancy::ReviewMode::default(),
            find: crate::find::Options::default(),
            retime_on_open: true,
            picture_youtube: true,
            picture_preview: picture::Preview::P1080,
            notes_agent: crate::agent_send::Agent::default(),
        }
    }
}
struct PendingLoad {
    path: PathBuf,
    started: Instant,
    receiver: Receiver<Result<Episode, LoadError>>,
    canceled: Arc<AtomicBool>,
}
impl Drop for PendingLoad {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
struct Filters {
    search: String,
    speaker: Option<usize>,
    failed_only: bool,
}
#[cfg(test)]
impl Filters {
    fn matches(&self, episode: &Episode) -> Vec<bool> {
        let query = self.search.to_lowercase();
        episode
            .turns
            .iter()
            .map(|turn| {
                self.speaker.is_none_or(|s| s == turn.speaker_idx)
                    && (!self.failed_only || turn.verification == V::Failed)
                    && (query.is_empty()
                        || turn.first_words.to_lowercase().contains(&query)
                        || episode.speakers[turn.speaker_idx]
                            .name
                            .to_lowercase()
                            .contains(&query)
                        || format!("{:03}", turn.index).contains(&query))
            })
            .collect()
    }
}

/// Playback state of the transport. `AudioOut` mirrors it; the transition
/// functions below are pure and unit-tested without audio hardware.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Transport {
    #[default]
    Idle,
    Playing(usize),
    Paused(usize),
}
impl Transport {
    pub(crate) fn turn(self) -> Option<usize> {
        match self {
            Self::Idle => None,
            Self::Playing(t) | Self::Paused(t) => Some(t),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpaceAction {
    Play(usize),
    Pause,
    Resume,
    /// The selected turn has no audio; the caller shows the Missing audio state.
    Missing(usize),
    Nothing,
}
/// Space: play the selection, toggle pause on the playing turn, or switch to
/// the newly selected turn. A missing-audio turn never starts playing.
fn space_action(
    transport: Transport,
    selected: Option<usize>,
    playable: impl Fn(usize) -> bool,
) -> (Transport, SpaceAction) {
    let Some(turn) = selected else {
        return (transport, SpaceAction::Nothing);
    };
    if !playable(turn) {
        return (Transport::Idle, SpaceAction::Missing(turn));
    }
    match transport {
        Transport::Idle => (Transport::Playing(turn), SpaceAction::Play(turn)),
        Transport::Playing(t) if t == turn => (Transport::Paused(t), SpaceAction::Pause),
        Transport::Playing(_) => (Transport::Playing(turn), SpaceAction::Play(turn)),
        Transport::Paused(t) if t == turn => (Transport::Playing(t), SpaceAction::Resume),
        Transport::Paused(_) => (Transport::Playing(turn), SpaceAction::Play(turn)),
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EscAction {
    Stop,
    Nothing,
}
/// Esc stops playback; with nothing playing it leaves the transport alone.
fn esc_action(transport: Transport) -> (Transport, EscAction) {
    if transport.turn().is_some() {
        (Transport::Idle, EscAction::Stop)
    } else {
        (transport, EscAction::Nothing)
    }
}

/// Key repeats and typed "n" characters from a held N key.
fn drop_held_n(events: &mut Vec<egui::Event>) {
    events.retain(|event| match event {
        egui::Event::Text(text) => !text.eq_ignore_ascii_case("n"),
        egui::Event::Key {
            key: egui::Key::N,
            repeat: true,
            ..
        } => false,
        _ => true,
    });
}

fn note_shortcut_allowed(text_focused: bool, dialog_open: bool) -> bool {
    !text_focused && !dialog_open
}

fn note_playhead(
    episode: &Episode,
    transport: Transport,
    selected: Option<usize>,
    audio_position: Duration,
) -> Option<(usize, u64, u64)> {
    let index = transport.turn().or(selected)?;
    let turn = episode.turns.get(index)?;
    let offset = if transport.turn().is_some() {
        (audio_position.as_millis() as u64).min(turn.end_ms.saturating_sub(turn.start_ms))
    } else {
        0
    };
    Some((index, offset, turn.start_ms.saturating_add(offset)))
}
/// Auto-advance target: the next visible turn after `current` that has audio
/// (a missing-audio turn cannot play, so it is skipped). `None` at the end of
/// the visible list — playback stops there — or when `current` is not visible.
fn advance_target(episode: &Episode, visible: &[usize], current: usize) -> Option<usize> {
    visible
        .iter()
        .skip_while(|i| **i != current)
        .skip(1)
        .find(|i| episode.turns[**i].verification != V::MissingAudio)
        .copied()
}
/// Previous/next visible turn relative to the selection, for the inspector's
/// buttons; with no visible selection, Previous wraps to the last visible turn
/// and Next to the first (matching Up/Down).
fn neighbour_targets(visible: &[usize], current: Option<usize>) -> (Option<usize>, Option<usize>) {
    match current.and_then(|c| visible.iter().position(|i| *i == c)) {
        Some(pos) => (
            pos.checked_sub(1).map(|p| visible[p]),
            visible.get(pos + 1).copied(),
        ),
        None => (visible.last().copied(), visible.first().copied()),
    }
}
#[derive(Default)]
pub struct Browser {
    project: phase_l::PhaseL,
    makers: phase_m_ui::PhaseMUi,
    phase: phase_j::PhaseJ,
    editing: editing::Editing,
    find: find_replace::FindReplace,
    table_cache: table::TextCache,
    jobs: jobs::Jobs,
    notes: notes::NotesUi,
    review_marks: Option<crate::review_marks::Store>,
    review_run: Option<crate::review_marks::ReviewRun>,
    review_undo: Option<ReviewUndo>,
    notes_agents: Vec<(crate::agent_send::Agent, PathBuf)>,
    installer: installer::Installer,
    export_command: Option<Result<ExportCommand, String>>,
    live_task: Option<DawTask>,
    logic_task: Option<DawTask>,
    final_cut_task: Option<DawTask>,
    daw_notice: Option<Result<String, String>>,
    episode: Option<Episode>,
    ai: crate::ai_sidebar::AiSidebar,
    pending: Option<PendingLoad>,
    error: Option<(PathBuf, String)>,
    preferences: Preferences,
    selected: Option<usize>,
    filters: Filters,
    timeline: TimelineView,
    overview: Vec<Option<usize>>,
    scroll_to: Option<usize>,
    focus_search: bool,
    persist: bool,
    capture: Option<capture::Capture>,
    pending_select: Option<usize>,
    select_error: Option<String>,
    /// The audio output; `None` only in headless tests, `Some(Err)` when no
    /// output device could be opened.
    audio: Option<Result<AudioOut, String>>,
    transport: Transport,
    muted: bool,
    /// Last output-device loss from the stream error callback. While set, the
    /// transport is paused and playback controls stay disabled until a working
    /// output is chosen.
    device_error: Option<String>,
    /// The Unavailable device card is hidden (but the error stays active).
    device_card_dismissed: bool,
    waveforms: Option<Waveforms>,
    retime_arm: bool,
    auto_retime_job: Option<Receiver<Result<crate::retime::Preview, String>>>,
    auto_retime_apply: Option<Receiver<Result<(crate::checkpoint::Checkpoint, usize), String>>>,
    retime_banner: Option<(String, crate::checkpoint::Checkpoint)>,
    /// Show the Missing audio card for the selected turn.
    missing_audio_card: bool,
    /// Transient playback/open notices, shown in the status bar.
    audio_notice: Option<String>,
    /// Cached `AudioOut::outputs()`; refreshed at startup, on device errors
    /// and whenever a device menu opens.
    device_list: Vec<String>,
    /// Probe cache for the inspector FILE field and the idle duration, keyed
    /// by turn id so it is recomputed only when the selection changes.
    selected_media: Option<(String, SelectedMedia)>,
    /// Settings window (⌘, / gear).
    settings_open: bool,
    /// QR the iPad or iPhone Duo scans to learn this Mac's remote address.
    pair_open: bool,
    pair_endpoint: Option<Result<String, String>>,
    /// Reviewer decision form for the Verification inspector (Phase H5).
    review: Option<crate::review::DecisionForm>,
    /// In-flight `scriptcast-review add` result.
    review_save: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    /// Full-screen discrepancy review (Phase H4).
    discrepancy_open: bool,
    discrepancy_card: usize,
    /// Episode-level Mix editor; this replaces the workspace while open.
    mix: phase_n::MixUi,
    /// Open discrepancy review once `--review` selection lands.
    pending_review: bool,
    /// Capture aid: open the composer after `--select` resolves.
    pending_note_composer: bool,
    /// Snapshot harness: fixture data only, no project tool, shell, or PATH lookup.
    pub(crate) harness: bool,
    /// Shot list for the episode currently open. Absent when the project names none.
    picture: picture::Source,
    /// Watches the open episode's files; see `poll_live`.
    live: Option<crate::live_refresh::Watch>,
    live_next: Option<Instant>,
    live_load: Option<LiveLoad>,
    /// The open one-line human hearing check, if any.
    human_heard: Option<crate::human_verdicts::Draft>,
    /// Picture-only window mode. The viewport's prior fullscreen state is restored on exit.
    picture_fullscreen: bool,
    picture_was_fullscreen: bool,
    picture_fullscreen_since: Option<Instant>,
    picture_for: Option<PathBuf>,
    /// Last still drawn in the inspector, keyed by path and mtime.
    picture_tex: Option<(PathBuf, SystemTime, egui::TextureHandle)>,
    /// Decoder for the silent run under the playhead.
    motion: motion::Player,
    /// Stage stills column (R8); `None` when the episode names no plan.
    stage: Option<crate::stage_view::StageView>,
    /// Router queue for stage selections; set alongside `stage`.
    stage_client: Option<crate::router_client::JsonlQueueClient>,
    /// Why the stage plan failed to load, shown in the stage column.
    stage_error: Option<String>,
    stage_plan_override: Option<PathBuf>,
    stage_stills_override: Option<PathBuf>,
    stage_queue_override: Option<PathBuf>,
}

/// Column peaks for the scrolling playback waveform. Rebuilt when the turn,
/// its duration, or the bar width changes. A playing frame only slices it.
fn wave_strip(
    ui: &Ui,
    turn: usize,
    env: &waveform::Envelope,
    dur_sec: f32,
    bar_secs: f32,
) -> Arc<Vec<f32>> {
    let id = ui.id().with((
        "wave-strip",
        turn,
        dur_sec.to_bits(),
        bar_secs.to_bits(),
        Arc::as_ptr(&env.peaks) as usize,
    ));
    if let Some(hit) = ui.data(|data| data.get_temp::<Arc<Vec<f32>>>(id)) {
        return hit;
    }
    let strip = Arc::new(waveform::strip(env, dur_sec, bar_secs));
    ui.data_mut(|data| data.insert_temp(id, Arc::clone(&strip)));
    strip
}

struct SelectedMedia {
    file_line: String,
    duration: Option<Duration>,
}
impl Browser {
    pub(crate) fn open_installer(&mut self) {
        self.installer.open = true;
    }
    fn new(cc: &eframe::CreationContext<'_>, cli: &capture::Cli) -> Self {
        let mut preferences = if cli.effective_fresh() {
            Preferences::default()
        } else {
            cc.storage
                .and_then(|s| eframe::get_value(s, STORAGE_KEY))
                .unwrap_or_default()
        };
        if cli.no_gapless {
            preferences.gapless = false;
        }
        if let Some((timeline_height, inspector_width)) = cli.layout {
            preferences.timeline_height = Some(timeline_height);
            preferences.inspector_width = Some(inspector_width);
        }
        if cli.inspector_hidden {
            preferences.inspector_hidden = true;
        }
        if cli.ai_sidebar {
            preferences.show_ai = true;
        }
        if let Some(mode) = cli.edit_mode {
            preferences.edit_mode = mode;
        }
        if let Some(mode) = cli.review_mode {
            preferences.discrepancy_mode = mode;
        }
        t::apply(&cc.egui_ctx);
        t::set_appearance(&cc.egui_ctx, preferences.appearance);
        let muted = cli.effective_muted();
        let (audio, audio_notice) = match AudioOut::open(preferences.output_device.as_deref()) {
            Ok(mut audio) => {
                audio.set_muted(muted);
                let notice = audio.take_notice();
                (Some(Ok(audio)), notice)
            }
            Err(message) => (
                Some(Err(message.clone())),
                Some(format!("Audio output unavailable: {message}")),
            ),
        };
        let mut app = Self {
            jobs: jobs::Jobs {
                login: Some(cli::start_login_path()),
                mode: cli.inspector,
                auto_confirm: cli.confirm.clone(),
                auto_run: cli.run.clone(),
                running_screenshot: cli.running_screenshot.clone(),
                ..Default::default()
            },
            preferences,
            persist: cli.persist(),
            capture: cli.screenshot.clone().map(|path| {
                capture::Capture::new(path, cli.play, cli.at, cli.simulate_device_loss)
            }),
            pending_select: cli.select,
            audio,
            audio_notice,
            muted,
            device_list: AudioOut::outputs(),
            settings_open: cli.settings || cli.project_data.as_deref() == Some("toml"),
            pair_open: false,
            pair_endpoint: None,
            pending_review: cli.review.is_some(),
            notes: notes::NotesUi::default(),
            notes_agents: crate::agent_send::Agent::ALL
                .into_iter()
                .filter_map(|agent| crate::agent_send::locate(agent).map(|path| (agent, path)))
                .collect(),
            ..Self::default()
        };
        if let Some(state) = cli.install_sheet.as_deref() {
            app.installer.force(state);
        }
        app.installer.dismissed = app.preferences.installer_dismissed_version.as_deref()
            == Some(env!("CARGO_PKG_VERSION"));
        app.installer.start_detection();
        app.apply_capture_cli(&cc.egui_ctx, cli, true);
        app
    }

    /// Capture flags shared by the windowed app and the headless snapshot harness.
    /// `live` starts the async episode/project loaders. The harness passes `false`
    /// and installs the fixture episode synchronously, with audio left closed.
    fn apply_capture_cli(&mut self, ctx: &egui::Context, cli: &capture::Cli, live: bool) {
        self.stage_plan_override = cli.stage_plan.clone();
        self.stage_stills_override = cli.stage_stills.clone();
        self.stage_queue_override = cli.stage_queue.clone();
        self.init_phase_j(cli);
        self.project.picker = cli.project_picker;
        self.project.select_id = cli.project_select.clone().unwrap_or_default();
        if let Some(tab) = &cli.project_data {
            self.project.tab = tab.clone();
            self.project.data_open = tab != "toml";
        }
        if live
            && let Some(root) = cli
                .project_root
                .clone()
                .or_else(|| std::env::var_os("SCRIPTCAST_PROJECT").map(PathBuf::from))
        {
            self.load_project(root, ctx);
        }
        self.apply_phase_m_cli(cli);
        self.editing.capture_open = cli.edit || cli.edit_turn.is_some();
        if let Some(path) = &cli.failed_job_fixture {
            let log = std::fs::read_to_string(path).unwrap_or_else(|e| e.to_string());
            let message = crate::detached::failure_banner("Detect changes", &log);
            self.jobs.failure = Some(jobs::JobFailure {
                message,
                log,
                show_log: false,
            });
            self.jobs.mode = Some(InspectorMode::Jobs);
        }
        self.editing.k.context_capture = cli.context_menu.is_some();
        self.editing.k.capture_insert = cli.new_turn_after.is_some();
        self.editing.k.capture_speaker = cli.new_turn_speaker.clone();
        self.editing.toolbar.raw = cli.raw_script;
        self.editing.toolbar.picker = cli.clip_picker;
        self.editing.toolbar.select_first = cli.clip_picker;
        self.find.capture_query = cli.find.clone();
        if cli.note_composer {
            self.pending_note_composer = true;
        }
        if let Some(replacement) = &cli.replace {
            self.find.replacement = replacement.clone();
            self.find.replace_open = true;
        }
        if live
            && let Some(path) = cli.episode.clone().or_else(|| {
                (!cli.project_picker)
                    .then(|| self.preferences.last_episode.clone())
                    .flatten()
            })
        {
            self.open(path, ctx);
        }
    }

    /// Headless app for snapshot tests. Audio stays closed. Episode load is
    /// synchronous. Project screens use the phase L report fixture instead of
    /// the Python tool. Script turns come from the fixture dialogue so the
    /// editor and speaker menu do not spawn `scriptcast`.
    pub fn for_harness(
        ctx: &egui::Context,
        args: impl IntoIterator<Item = std::ffi::OsString>,
    ) -> Self {
        crate::use_fixed_clock();
        crate::episode::ignore_project_env(true);
        let cli = capture::Cli::parse(args).unwrap_or_else(|message| panic!("{message}"));
        // README captures of a real episode need the script text, which comes from the CLI.
        let live_harness = std::env::var_os("SCRIPTCAST_HARNESS_LIVE").is_some();
        let _ = std::env::set_current_dir(env!("CARGO_MANIFEST_DIR"));
        let mut app = Self {
            preferences: Preferences::default(),
            pending_select: cli.select,
            muted: true,
            harness: true,
            settings_open: cli.settings || cli.project_data.as_deref() == Some("toml"),
            pair_open: false,
            pair_endpoint: None,
            pending_review: cli.review.is_some(),
            jobs: jobs::Jobs {
                mode: cli.inspector,
                ..Default::default()
            },
            ..Self::default()
        };
        if let Some(mode) = cli.edit_mode {
            app.preferences.edit_mode = mode;
        }
        app.ai = crate::ai_sidebar::AiSidebar::new(
            Box::new(crate::ai_sidebar::MemoryClient::default()),
            Box::new(crate::ai_sidebar::SttStub),
        );
        app.ai.expanded = cli.ai_sidebar;
        app.preferences.show_ai = cli.ai_sidebar;
        if let Some(mode) = cli.review_mode {
            app.preferences.discrepancy_mode = mode;
        }
        app.apply_capture_cli(ctx, &cli, false);
        if let Some(path) = &cli.episode {
            let episode = Episode::load(path).unwrap_or_else(|error| panic!("{error}"));
            app.accept_episode(episode, ctx);
            if !live_harness
                && let Some(episode) = app.episode.as_mut()
            {
                episode.project_root = None;
            }
        }
        if live_harness {
            let cli_dir = std::env::var_os("SCRIPTCAST_HARNESS_CLI").map(std::path::PathBuf::from);
            app.export_command = Some(crate::cli::resolve_export(cli_dir.as_deref()));
        }
        app.jobs.resolving = None;
        if !live_harness {
            app.editing.load_requested = false;
        }
        app.retime_arm = false;
        if cli.edit || cli.context_menu.is_some() || cli.tag_toolbar.is_some() {
            install_fixture_script(&mut app, cli.tag_toolbar.is_some());
        }
        if cli.project_data.is_some()
            || cli.audition_fixture.is_some()
            || cli.words_fixture.is_some()
        {
            install_project_fixture(&mut app);
        }
        if cli.new_episode.is_some() {
            // Canonicalizing the script walks to a project root and paints a machine path.
            app.phase.options.script = "tests/fixtures/script.md".into();
            app.phase.options.voices = "tests/fixtures/voices.yaml".into();
            app.phase.options.output = "tests/fixtures".into();
            app.phase.project = None;
            app.phase.options.episode_id = "script".into();
        }
        app.poll_editing(ctx);
        app
    }

    /// One headless frame: the same polls as `eframe::App`, then `show`.
    pub fn harness_frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll_load(&ctx);
        self.poll_project(&ctx);
        self.poll_jobs(&ctx);
        self.poll_phase_j(&ctx);
        self.poll_phase_m(&ctx);
        self.poll_editing(&ctx);
        self.poll_auto_retime(&ctx);
        self.refresh_find();
        self.poll_review_save();
        self.poll_daw();
        self.poll_audio(&ctx);
        self.installer.poll(&ctx);
        if let Some(Err(error)) = self.project.media.as_mut() {
            *error = stable_tool_text(error);
        }
        self.project.error = self
            .project
            .error
            .iter()
            .map(|error| stable_tool_text(error))
            .collect();
        self.show(ui);
        self.installer.show(ui.ctx());
    }
    fn open(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.project.picker = false;
        if self.jobs.busy() || self.editing.busy() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let worker_path = path.clone();
        let canceled = Arc::new(AtomicBool::new(false));
        let worker_canceled = Arc::clone(&canceled);
        let repaint = ctx.clone();
        // Replacing the receiver invalidates any previous request. Late results
        // can never overwrite a newer open or a user's cancellation.
        std::thread::spawn(move || {
            let result = if worker_path.join("_jobs").is_dir() {
                crate::new_episode::load_live(&worker_path)
            } else {
                Episode::load_cancellable(&worker_path, &worker_canceled)
            };
            let _ = sender.send(result);
            repaint.request_repaint();
        });
        self.pending = Some(PendingLoad {
            path,
            started: Instant::now(),
            receiver,
            canceled,
        });
        self.error = None;
        ctx.request_repaint_after(LOAD_NOTICE_DELAY);
    }
    fn pick(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open rendered episode directory")
            .pick_folder()
        {
            self.open(path, ctx);
        }
    }
    fn reload(&mut self, ctx: &egui::Context) {
        self.export_command = None;
        if let Some(e) = &self.episode {
            self.open(e.dir.clone(), ctx);
        }
    }

    fn start_human_heard(&mut self, turn: usize, in_card: bool, ctx: &egui::Context) {
        let Some(text) = self
            .episode
            .as_ref()
            .and_then(|episode| episode.turns.get(turn))
            .map(crate::human_verdicts::expected)
        else {
            return;
        };
        self.human_heard = Some(crate::human_verdicts::Draft {
            turn,
            text: text.to_owned(),
            in_card,
            focus: true,
        });
        self.select(turn);
        ctx.request_repaint();
    }

    fn save_human_heard(&mut self) {
        let Some(draft) = self.human_heard.take() else {
            return;
        };
        let sounds_right = self
            .episode
            .as_ref()
            .and_then(|episode| episode.turns.get(draft.turn))
            .is_some_and(|item| {
                crate::human_verdicts::same_words(
                    crate::human_verdicts::expected(item),
                    &draft.text,
                )
            });
        let verdict = if sounds_right {
            crate::human_verdicts::Verdict::SoundsRight
        } else {
            crate::human_verdicts::Verdict::AudioWrong
        };
        let heard = (!sounds_right).then(|| draft.text.trim().to_owned());
        self.record_human_verdict(draft.turn, verdict, heard);
    }

    fn record_human_verdict(
        &mut self,
        turn: usize,
        verdict: crate::human_verdicts::Verdict,
        human_heard: Option<String>,
    ) {
        let Some(episode) = self.episode.as_ref() else {
            return;
        };
        let Some(item) = episode.turns.get(turn) else {
            return;
        };
        let project_dir = episode
            .voices_path
            .as_deref()
            .and_then(crate::review::project_dir_from_voices)
            .unwrap_or_else(|| episode.dir.clone());
        let result = crate::human_verdicts::append(
            &project_dir.join("human_verdicts.jsonl"),
            &crate::human_verdicts::default_training_root(),
            &episode.manifest.episode_id,
            item,
            verdict,
            human_heard.clone(),
        );
        let record = match result {
            Ok(record) => record,
            Err(error) => {
                self.audio_notice = Some(format!("Could not save human verdict: {error}"));
                return;
            }
        };
        let item = &mut self.episode.as_mut().unwrap().turns[turn];
        if verdict == crate::human_verdicts::Verdict::Undo {
            item.human_verdict = None;
            item.verification = crate::human_verdicts::checker_state(item);
        } else {
            crate::human_verdicts::apply(
                item,
                Some(crate::human_verdicts::Applied {
                    expected_text: record.expected_text,
                    verdict,
                    human_heard,
                }),
            );
        }
        if verdict == crate::human_verdicts::Verdict::SoundsRight {
            self.jobs.selected.remove(&turn);
        }
        if self.episode.as_ref().unwrap().count(V::Failed) == 0 {
            self.filters.failed_only = false;
        }
        self.table_cache = table::TextCache::default();
    }

    fn set_picture_fullscreen(&mut self, ctx: &egui::Context, enabled: bool) {
        if self.picture_fullscreen == enabled {
            return;
        }
        if enabled {
            self.picture_was_fullscreen =
                ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            self.picture_fullscreen_since = Some(Instant::now());
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(
                self.picture_was_fullscreen,
            ));
            self.picture_fullscreen_since = None;
        }
        self.picture_fullscreen = enabled;
        ctx.request_repaint();
    }
    fn poll_load(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.pending else {
            return;
        };
        let result = match pending.receiver.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(LoadError {
                path: pending.path.clone(),
                cause: "Episode loader stopped unexpectedly".into(),
            }),
        };
        let path = self.pending.take().expect("pending request").path.clone();
        match result {
            Ok(episode) => self.accept_episode(episode, ctx),
            Err(error) => self.error = Some((path, error.to_string())),
        }
    }
    fn live_stamp(episode: &Episode) -> crate::live_refresh::Stamp {
        let verdicts = episode
            .voices_path
            .as_deref()
            .and_then(crate::review::project_dir_from_voices)
            .unwrap_or_else(|| episode.dir.clone())
            .join("human_verdicts.jsonl");
        crate::live_refresh::Stamp::take(&episode.dir, &verdicts, episode.script_path.as_deref())
    }

    /// Once a second, fold changes made on disk into the open window.
    fn poll_live(&mut self, ctx: &egui::Context) {
        if self.harness || self.capture.is_some() || self.pending.is_some() {
            return;
        }
        if let Some(load) = &self.live_load {
            match load.receiver.try_recv() {
                Ok(result) => {
                    let load = self.live_load.take().expect("live load");
                    // A failed read is dropped; the next write raises it again.
                    if let Ok(fresh) = result
                        && !self.apply_live_results(fresh)
                    {
                        self.reload(ctx);
                    }
                    if let Some(watch) = self.live.as_mut() {
                        watch.accept(load.stamp);
                    }
                    ctx.request_repaint();
                }
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(LIVE_TICK),
                Err(mpsc::TryRecvError::Disconnected) => self.live_load = None,
            }
            return;
        }
        let now = Instant::now();
        if self.live_next.is_some_and(|next| now < next) {
            return;
        }
        self.live_next = Some(now + LIVE_TICK);
        let Some(episode) = self.episode.as_ref() else {
            return;
        };
        let stamp = Self::live_stamp(episode);
        let dir = episode.dir.clone();
        let Some((change, stamp)) = self.live.as_mut().and_then(|watch| watch.poll(stamp)) else {
            return;
        };
        let unsaved = self.editing.draft.is_some();
        if change.layout {
            // A full reload stops audio, so it waits for a quiet moment.
            if matches!(self.transport, Transport::Playing(_))
                || unsaved
                || self.editing.busy()
                || self.jobs.busy()
            {
                return;
            }
            self.reload(ctx);
            return;
        }
        if change.script {
            if unsaved {
                return;
            }
            self.editing.invalidate();
        }
        if !change.results {
            if let Some(watch) = self.live.as_mut() {
                watch.accept(stamp);
            }
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        std::thread::spawn(move || {
            let result = if dir.join("_jobs").is_dir() {
                crate::new_episode::load_live(&dir)
            } else {
                Episode::load(&dir)
            };
            let _ = sender.send(result);
            repaint.request_repaint();
        });
        self.live_load = Some(LiveLoad { receiver, stamp });
    }

    /// Take new check results without disturbing playback, selection or scroll.
    /// False when the turns themselves differ and a full reload is needed.
    fn apply_live_results(&mut self, fresh: Episode) -> bool {
        let Some(current) = self.episode.as_mut() else {
            return true;
        };
        if current.dir != fresh.dir {
            return true;
        }
        if current.turns.len() != fresh.turns.len()
            || current.turns.iter().zip(&fresh.turns).any(|(a, b)| a.id != b.id)
        {
            return false;
        }
        for (turn, new) in current.turns.iter_mut().zip(fresh.turns) {
            turn.verify = new.verify;
            turn.verification = new.verification;
            turn.human_verdict = new.human_verdict;
            turn.audio_hashes = new.audio_hashes;
        }
        current.stress_mtime = fresh.stress_mtime;
        current.stress_ensemble = fresh.stress_ensemble;
        current.read_along = fresh.read_along;
        current.clip_transcripts = fresh.clip_transcripts;
        current.script_in_sync = fresh.script_in_sync;
        current.warnings = fresh.warnings;
        if current.count(V::Failed) == 0 {
            self.filters.failed_only = false;
        }
        self.table_cache = table::TextCache::default();
        true
    }

    fn accept_episode(&mut self, episode: Episode, ctx: &egui::Context) {
        self.export_command = None;
        self.daw_notice = None;
        // Reloading replaces the WAV paths under any playing player; stop first.
        self.stop_audio();
        self.missing_audio_card = false;
        self.selected_media = None;
        self.waveforms = None; // Drop old ones before starting new
        self.waveforms = Some(Waveforms::start(&episode, ctx.clone()));
        let same = self
            .episode
            .as_ref()
            .is_some_and(|old| old.dir == episode.dir);
        let previous_row = self.selected;
        let selected_id = if same {
            self.selected
                .and_then(|i| self.episode.as_ref()?.turns.get(i))
                .map(|t| t.id.clone())
        } else {
            None
        };
        self.selected = selected_id
            .and_then(|id| episode.turns.iter().position(|t| t.id == id))
            .or_else(|| previous_row.filter(|i| same && *i < episode.turns.len()));
        let mut restored = None;
        if !same
            && self.selected.is_none()
            && let Some(spot) = self.preferences.spots.get(&*episode.dir.to_string_lossy())
        {
            restored = episode
                .turns
                .iter()
                .position(|turn| turn.id == spot.turn_id)
                .or_else(|| Some(spot.turn).filter(|index| *index < episode.turns.len()));
            self.selected = restored;
        }
        if !same {
            self.jobs.regenerated.clear();
            self.jobs.timing_follow_up = None;
            if self.episode.is_some() {
                self.editing.k = phase_k::PhaseK::default();
            }
            self.filters = Filters::default();
            self.timeline = TimelineView::initial(episode.total_ms);
        } else {
            self.timeline.zoom(1.0, episode.total_ms);
        }
        if let Some(turn) = restored.and_then(|index| episode.turns.get(index)) {
            self.timeline
                .reveal(turn.start_ms, turn.end_ms, episode.total_ms);
        }
        if episode.count(V::Failed) == 0 {
            self.filters.failed_only = false;
        }
        if self
            .filters
            .speaker
            .is_some_and(|s| s >= episode.speakers.len())
        {
            self.filters.speaker = None;
        }
        self.overview = episode.overview_sections(overview_section_count(episode.total_ms));
        self.preferences.last_episode = Some(episode.dir.clone());
        self.preferences.recent.retain(|r| r.path != episode.dir);
        self.preferences.recent.insert(
            0,
            RecentEpisode {
                id: episode.manifest.episode_id.clone(),
                path: episode.dir.clone(),
                opened: now(),
                turns: episode.turns.len(),
                total_ms: episode.total_ms,
            },
        );
        self.preferences.recent.truncate(5);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "scriptCast — {}",
            episode.manifest.episode_id
        )));
        self.editing.cancel();
        self.editing.invalidate();
        self.editing.manifest_len = Some(episode.turns.len());
        self.live = Some(crate::live_refresh::Watch::new(Self::live_stamp(&episode)));
        self.live_load = None;
        self.episode = Some(episode);
        self.notes.open(&self.episode.as_ref().unwrap().dir);
        let episode = self.episode.as_ref().unwrap();
        self.review_marks = Some(
            if self.harness && !episode.dir.join("review_marks.json").exists() {
                crate::review_marks::Store::baseline(&episode.dir, &episode.manifest)
            } else {
                crate::review_marks::Store::open(&episode.dir, &episode.manifest)
            },
        );
        self.review_run = None;
        self.review_undo = None;
        if !self.harness && self.persist {
            // Load Phonon now so hold-N dictation is ready when it is needed.
            self.notes.warm_dictation(
                self.episode.as_ref().unwrap().project_root.as_deref(),
                ctx,
            );
        }
        self.error = None;
        self.load_stage();
        self.jobs.selected.clear();
        self.reattach_phase_j();
        self.refresh_checkpoints();
        self.refresh_commands(ctx);
        if self.auto_retime_job.is_none() && self.auto_retime_apply.is_none() {
            self.retime_arm = true;
        }
        // Reset virtual scroll on a new episode; preserve/reveal selection on reload.
        self.scroll_to = self.selected.or(Some(0));
        if let Some(want) = self.pending_select.take() {
            let episode = self.episode.as_ref().expect("just accepted");
            let position = episode.turns.iter().position(|turn| turn.index == want);
            let count = episode.turns.len();
            match position {
                Some(position) => {
                    self.select(position);
                    if self.pending_note_composer {
                        self.pending_note_composer = false;
                        self.open_note_composer(ctx);
                    }
                    if self.pending_review {
                        self.pending_review = false;
                        self.open_discrepancy_review();
                    }
                }
                None => {
                    self.pending_review = false;
                    self.select_error = Some(format!(
                        "episode has no manifest turn {want} ({count} turns loaded)"
                    ));
                }
            }
        }
    }

    fn open_note_composer(&mut self, ctx: &egui::Context) {
        if let Transport::Playing(index) = self.transport {
            if let Some(Ok(audio)) = self.audio.as_mut() {
                audio.pause();
            }
            self.transport = Transport::Paused(index);
        }
        let Some(episode) = self.episode.as_ref() else {
            return;
        };
        let Some((index, offset_ms, ms)) = note_playhead(
            episode,
            self.transport,
            self.selected,
            self.audio_position(),
        ) else {
            return;
        };
        let turn = &episode.turns[index];
        let body = self
            .editing
            .body(index)
            .filter(|body| !body.trim().is_empty());
        let line = notes::excerpt(body.unwrap_or(&turn.first_words));
        self.notes.begin(notes::Note {
            id: notes::new_id(),
            turn_id: turn.id.clone(),
            turn: turn.index,
            offset_ms,
            ms,
            speaker: episode.speakers[turn.speaker_idx].name.clone(),
            line,
            text: String::new(),
            status: "open".into(),
            created: notes::now_rfc3339(),
            extra: serde_json::Map::new(),
        });
        self.notes
            .warm_dictation(episode.project_root.as_deref(), ctx);
    }

    fn jump_to_note(&mut self, note: notes::Resolved) {
        let Some(index) = note.turn_idx else { return };
        if !self.select(index) {
            return;
        }
        self.stop_audio();
        let Some(turn) = self
            .episode
            .as_ref()
            .and_then(|episode| episode.turns.get(index))
        else {
            return;
        };
        if turn.verification == V::MissingAudio || turn.wav_paths.is_empty() {
            return;
        }
        let wavs = turn.wav_paths.clone();
        let (segment, within, concatenated) = self
            .episode
            .as_ref()
            .and_then(|episode| episode.manifest.turns.get(index))
            .map(|entry| crate::word_timings::playback_seek(entry, note.offset_ms))
            .unwrap_or((0, note.offset_ms, note.offset_ms));
        let fallback = Duration::from_millis(turn.end_ms.saturating_sub(turn.start_ms));
        if let Some(Ok(audio)) = self.audio.as_mut() {
            audio.set_fallback_duration(fallback);
            match audio.prepare_paused_at(
                index,
                &wavs,
                segment,
                Duration::from_millis(within),
                Duration::from_millis(concatenated),
            ) {
                Ok(()) => {
                    self.transport = Transport::Paused(index);
                    self.audio_notice = None;
                }
                Err(error) => self.audio_notice = Some(error),
            }
        }
    }

    fn seek_episode_time(&mut self, ms: u64) {
        let Some((index, offset, wavs, fallback, seek)) =
            self.episode.as_ref().and_then(|episode| {
                let index = episode
                    .turns
                    .iter()
                    .position(|turn| turn.start_ms <= ms && ms < turn.end_ms)
                    .or_else(|| {
                        episode
                            .turns
                            .iter()
                            .enumerate()
                            .min_by_key(|(_, turn)| turn.start_ms.abs_diff(ms))
                            .map(|(index, _)| index)
                    })?;
                let turn = episode.turns.get(index)?;
                if turn.wav_paths.is_empty() || turn.verification == V::MissingAudio {
                    return None;
                }
                let offset = ms.saturating_sub(turn.start_ms);
                let seek = episode
                    .manifest
                    .turns
                    .get(index)
                    .map(|entry| crate::word_timings::playback_seek(entry, offset))
                    .unwrap_or((0, offset, offset));
                Some((
                    index,
                    offset,
                    turn.wav_paths.clone(),
                    Duration::from_millis(turn.end_ms.saturating_sub(turn.start_ms)),
                    seek,
                ))
            })
        else {
            return;
        };
        let _ = offset;
        if !self.select(index) {
            return;
        }
        let was_playing = matches!(self.transport, Transport::Playing(_));
        self.stop_audio();
        if let Some(Ok(audio)) = self.audio.as_mut() {
            audio.set_fallback_duration(fallback);
            match audio.prepare_paused_at(
                index,
                &wavs,
                seek.0,
                Duration::from_millis(seek.1),
                Duration::from_millis(seek.2),
            ) {
                Ok(()) => {
                    if was_playing {
                        audio.resume();
                        self.transport = Transport::Playing(index);
                    } else {
                        self.transport = Transport::Paused(index);
                    }
                    self.audio_notice = None;
                }
                Err(error) => self.audio_notice = Some(error),
            }
        }
    }
    /// (Re)load the stage stills column for the open episode (R8). The plan
    /// defaults to `<episode>/stage_plan.json`; without one the column is
    /// absent and the browser is exactly as before. A plan that fails to
    /// parse keeps the column with the error instead of failing the open.
    fn load_stage(&mut self) {
        self.stage = None;
        self.stage_client = None;
        self.stage_error = None;
        let Some(episode) = &self.episode else {
            return;
        };
        let plan = match &self.stage_plan_override {
            Some(path) => Some(path.clone()),
            None => {
                let candidate = episode.dir.join("stage_plan.json");
                candidate.is_file().then_some(candidate)
            }
        };
        let Some(plan) = plan else {
            return;
        };
        let queue = self
            .stage_queue_override
            .clone()
            .unwrap_or_else(|| episode.dir.join("router-queue.jsonl"));
        match crate::stage_view::StageView::load(&plan, self.stage_stills_override.as_deref()) {
            Ok(view) => {
                self.stage_client = Some(crate::router_client::JsonlQueueClient::new(queue));
                self.stage = Some(view);
            }
            Err(error) => {
                self.stage_error = Some(error);
            }
        }
    }
    /// Keep the saved spot in step with the selected turn.
    fn remember_spot(&mut self) {
        let Some(episode) = &self.episode else { return };
        let Some((index, turn)) = self
            .selected
            .and_then(|index| Some((index, episode.turns.get(index)?)))
        else {
            return;
        };
        let key = episode.dir.to_string_lossy();
        let spot = Spot {
            turn_id: turn.id.clone(),
            turn: index,
        };
        if self.preferences.spots.get(&*key) != Some(&spot) {
            self.preferences.spots.insert(key.into_owned(), spot);
        }
    }

    fn select(&mut self, index: usize) -> bool {
        if !self.editing.allow_selection(index, false) {
            return false;
        }
        let mut switch = false;
        if let Some(e) = &self.episode
            && let Some(turn) = e.turns.get(index)
        {
            self.jobs.selected.clear();
            self.jobs.selected.insert(index);
            self.selected = Some(index);
            self.scroll_to = Some(index);
            self.timeline.reveal(turn.start_ms, turn.end_ms, e.total_ms);
            switch = self.transport.turn().is_some_and(|t| t != index);
        }
        // Selecting a different turn while playing switches playback
        // immediately; a turn with missing audio stops playback instead.
        if switch {
            let playable = self
                .episode
                .as_ref()
                .and_then(|e| e.turns.get(index))
                .is_some_and(|turn| turn.verification != V::MissingAudio);
            if playable {
                self.start_audio(index);
            } else {
                self.stop_audio();
            }
        }
        true
    }
    /// Space / the Play-Pause button.
    fn play_selected(&mut self) {
        // A lost device must be replaced through the device menu first;
        // resuming a dead stream would look like playback but stay silent.
        if self.device_error.is_some() {
            return;
        }
        let Some(e) = &self.episode else {
            return;
        };
        let playable = |i: usize| {
            e.turns
                .get(i)
                .is_some_and(|t| t.verification != V::MissingAudio)
        };
        let (_, action) = space_action(self.transport, self.selected, playable);
        match action {
            SpaceAction::Play(i) => self.start_audio(i),
            SpaceAction::Pause => {
                if let Some(Ok(audio)) = self.audio.as_mut() {
                    audio.pause();
                }
                if let Some(t) = self.transport.turn() {
                    self.transport = Transport::Paused(t);
                }
            }
            SpaceAction::Resume => {
                if let Some(Ok(audio)) = self.audio.as_mut() {
                    audio.resume();
                }
                if let Some(t) = self.transport.turn() {
                    self.transport = Transport::Playing(t);
                }
            }
            SpaceAction::Missing(_) => {
                self.stop_audio();
                self.missing_audio_card = true;
            }
            SpaceAction::Nothing => {}
        }
    }

    fn review_flags(&self) -> Vec<bool> {
        let Some(episode) = &self.episode else {
            return Vec::new();
        };
        let mut done = vec![false; episode.turns.len()];
        if let Some(store) = &self.notes.store {
            for note in store.resolved(episode) {
                if note.note.status == "done"
                    && let Some(turn) = note.turn_idx
                    && let Some(value) = done.get_mut(turn)
                {
                    *value = true;
                }
            }
        }
        done.into_iter()
            .enumerate()
            .map(|(turn, has_done_note)| {
                self.review_marks
                    .as_ref()
                    .is_some_and(|marks| marks.needs_review(turn, has_done_note))
            })
            .collect()
    }

    fn verify_turn(&mut self, turn: usize) -> bool {
        let Some(turn_id) = self
            .episode
            .as_ref()
            .and_then(|episode| episode.turns.get(turn))
            .map(|turn| turn.id.clone())
        else {
            return false;
        };
        let note_ids = match self
            .notes
            .store
            .as_mut()
            .map(|store| store.verify_done_for_turn(&turn_id))
            .transpose()
        {
            Ok(ids) => ids.unwrap_or_default(),
            Err(error) => {
                self.audio_notice = Some(error);
                return false;
            }
        };
        let result = self
            .review_marks
            .as_mut()
            .ok_or_else(|| "No review state loaded".to_owned())
            .and_then(|marks| marks.verify(turn));
        if let Err(error) = result {
            if let Some(store) = self.notes.store.as_mut() {
                let _ = store.restore_verified(&note_ids);
            }
            self.audio_notice = Some(error);
            return false;
        }
        self.review_undo = Some(ReviewUndo {
            turn,
            note_ids,
            until: Instant::now() + Duration::from_secs(6),
        });
        true
    }

    fn undo_review(&mut self) {
        let Some(undo) = self.review_undo.take() else {
            return;
        };
        let marks = self
            .review_marks
            .as_mut()
            .map(|marks| marks.undo(undo.turn))
            .transpose();
        let notes = self
            .notes
            .store
            .as_mut()
            .map(|store| store.restore_verified(&undo.note_ids))
            .transpose();
        if let Err(error) = marks.and(notes).map(|_| ()) {
            self.audio_notice = Some(error);
        }
    }

    fn start_review_run(&mut self, ctx: &egui::Context) {
        let queue = crate::review_marks::queue(&self.review_flags());
        let Some(run) = crate::review_marks::ReviewRun::new(queue) else {
            return;
        };
        let turn = run.current().unwrap();
        self.review_run = Some(run);
        self.select(turn);
        self.set_picture_fullscreen(ctx, true);
        self.start_audio(turn);
    }

    fn leave_review_run(&mut self, ctx: &egui::Context) {
        self.review_run = None;
        self.stop_audio();
        self.set_picture_fullscreen(ctx, false);
    }

    fn review_move(&mut self, delta: i8, play: bool) {
        let turn = self.review_run.as_mut().and_then(|run| {
            run.gap_until = None;
            if delta < 0 {
                run.previous()
            } else if delta > 0 {
                run.next()
            } else {
                run.current()
            }
        });
        if let Some(turn) = turn {
            self.stop_audio();
            self.select(turn);
            if play {
                self.start_audio(turn);
            }
        }
    }
    /// Start playback of turn `idx` (a playable turn) on the audio output.
    fn start_audio(&mut self, idx: usize) {
        let target = self
            .episode
            .as_ref()
            .and_then(|e| e.turns.get(idx))
            .map(|turn| {
                (
                    turn.wav_paths.clone(),
                    Duration::from_millis(turn.end_ms.saturating_sub(turn.start_ms)),
                )
            });
        let Some((wavs, fallback)) = target else {
            return;
        };
        match self.audio.as_mut() {
            Some(Ok(audio)) => {
                audio.set_fallback_duration(fallback);
                match audio.play(idx, &wavs) {
                    Ok(()) => {
                        self.transport = Transport::Playing(idx);
                        self.audio_notice = None;
                    }
                    Err(message) => {
                        self.transport = Transport::Idle;
                        self.audio_notice = Some(message);
                    }
                }
            }
            Some(Err(message)) => {
                let message = message.clone();
                self.audio_notice = Some(format!("Audio output unavailable: {message}"));
            }
            None => {}
        }
    }
    fn stop_audio(&mut self) {
        self.transport = Transport::Idle;
        if let Some(Ok(audio)) = self.audio.as_mut() {
            audio.stop();
        }
    }
    /// Natural end of the playing turn: with auto-advance, select and play the
    /// next visible turn with audio; otherwise (or at the list end) stop.
    fn on_playback_finished(&mut self, turn: usize) {
        self.stop_audio();
        if self.review_run.is_some() {
            let next = self.review_run.as_mut().and_then(|run| run.next());
            if let Some(next) = next {
                self.select(next);
                if let Some(run) = self.review_run.as_mut() {
                    run.begin_gap(Instant::now());
                }
            }
            return;
        }
        if !self.preferences.auto_advance {
            return;
        }
        let visible = self.visible_indices();
        let next = self
            .episode
            .as_ref()
            .and_then(|e| advance_target(e, &visible, turn));
        if let Some(next) = next {
            self.select(next);
            self.start_audio(next);
        }
    }
    /// The stream error callback reported the output device as gone: pause at
    /// the current position, keep the selection, show the recovery state.
    fn on_device_error(&mut self, message: String) {
        if let Some(Ok(audio)) = self.audio.as_mut() {
            audio.pause();
        }
        if let Some(t) = self.transport.turn() {
            self.transport = Transport::Paused(t);
        }
        self.device_list = AudioOut::outputs();
        self.device_card_dismissed = false;
        self.audio_notice = Some(format!("Output device lost: {message}"));
        self.device_error = Some(message);
    }
    /// Open a (possibly new) output device by name. A turn that was playing or
    /// paused resumes from its tracked position on the new device.
    fn choose_device(&mut self, name: String) {
        let resume = self.transport.turn().map(|t| (t, self.audio_position()));
        match AudioOut::open(Some(&name)) {
            Ok(mut audio) => {
                audio.set_muted(self.muted);
                if let Some(notice) = audio.take_notice() {
                    self.audio_notice = Some(notice);
                }
                self.audio = Some(Ok(audio));
                self.device_error = None;
                self.preferences.output_device = Some(name);
                if let Some((turn, position)) = resume {
                    self.start_audio(turn);
                    if matches!(self.transport, Transport::Playing(_))
                        && !position.is_zero()
                        && let Some(Ok(audio)) = self.audio.as_mut()
                    {
                        audio.seek(position);
                    }
                }
            }
            Err(message) => {
                self.audio_notice = Some(format!("Audio output unavailable: {message}"));
                self.audio = Some(Err(message));
            }
        }
    }
    fn audio_position(&self) -> Duration {
        self.audio
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map_or(Duration::ZERO, AudioOut::position)
    }
    /// Load the shot list once per episode directory. A project with no
    /// `youtube.shots` leaves the inspector unchanged.
    fn ensure_picture(&mut self) {
        let Some(episode) = &self.episode else {
            self.picture = picture::Source::Absent;
            self.picture_for = None;
            return;
        };
        if self.picture_for.as_ref() == Some(&episode.dir) {
            return;
        }
        let dir = episode.dir.clone();
        let root = episode.project_root.clone();
        self.picture_for = Some(dir.clone());
        self.picture_tex = None;
        self.motion.idle();
        self.picture = match root {
            Some(root) => picture::load_index(&root, &dir).unwrap_or_else(picture::Source::Failed),
            None => picture::Source::Absent,
        };
    }
    fn picture_frame(&mut self, turn: usize, position: Duration) -> Option<picture::Frame> {
        self.ensure_picture();
        let picture::Source::Ready(index) = &self.picture else {
            return None;
        };
        let episode = self.episode.as_ref()?;
        let row = episode.turns.get(turn)?;
        // The player concatenates segment WAVs and leaves out the gaps the
        // manifest keeps. The picture uses the same manifest clock as the
        // highlighted words.
        let playhead = if self.transport.turn() == Some(turn) {
            let cursor = u64::try_from(position.as_millis()).unwrap_or(u64::MAX);
            let within = episode
                .manifest
                .turns
                .get(turn)
                .map(|entry| crate::word_timings::manifest_position(entry, cursor))
                .unwrap_or(cursor);
            row.start_ms.saturating_add(within)
        } else {
            row.start_ms
        };
        let windows: Vec<(u64, u64)> = episode
            .turns
            .iter()
            .map(|turn| (turn.start_ms, turn.end_ms))
            .collect();
        let dir = episode.dir.clone();
        let youtube = self.preferences.picture_youtube;
        picture::at(index, &windows, turn, playhead, &dir, youtube)
    }
    fn cut_segment(&self) -> String {
        let picture::Source::Ready(index) = &self.picture else {
            return String::new();
        };
        let Some(episode) = &self.episode else {
            return String::new();
        };
        if index.shots.len() != episode.turns.len() {
            return String::new();
        }
        let Some(turn) = self.selected else {
            return String::new();
        };
        index
            .shots
            .get(turn)
            .map(|shot| shot.seg.clone())
            .unwrap_or_default()
    }
    fn visible_indices(&self) -> Vec<usize> {
        match &self.episode {
            Some(_) => self
                .find_visibility()
                .iter()
                .enumerate()
                .filter_map(|(i, v)| v.then_some(i))
                .collect(),
            None => Vec::new(),
        }
    }
    /// Refresh the inspector FILE field / idle duration probe cache when the
    /// selection moved to a different turn.
    fn refresh_selected_media(&mut self) {
        let current = self
            .selected
            .and_then(|i| self.episode.as_ref()?.turns.get(i))
            .map(|turn| (turn.id.clone(), turn.wav_paths.clone()));
        let stale = match (&self.selected_media, &current) {
            (Some((cached, _)), Some((id, _))) => cached != id,
            (None, Some(_)) => true,
            (Some(_), None) => {
                self.selected_media = None;
                false
            }
            (None, None) => false,
        };
        if stale && let Some((id, wavs)) = current {
            self.selected_media = Some((id, probe_turn(&wavs)));
        }
    }
    /// Device-error poll, natural-finish detection and the playing-only
    /// repaint cadence. Runs in `logic`, before any capture handling.
    fn poll_audio(&mut self, ctx: &egui::Context) {
        let gap_ready = self
            .review_run
            .as_ref()
            .and_then(|run| run.gap_until)
            .is_some_and(|until| Instant::now() >= until);
        if gap_ready {
            let turn = self.review_run.as_mut().and_then(|run| {
                run.gap_until = None;
                run.current()
            });
            if let Some(turn) = turn {
                self.start_audio(turn);
            }
        }
        let device_error = match self.audio.as_mut() {
            Some(Ok(audio)) => {
                audio.sync_queue();
                audio.take_device_error()
            }
            _ => None,
        };
        if let Some(message) = device_error {
            self.on_device_error(message);
        }
        if let Transport::Playing(turn) = self.transport {
            let finished = matches!(&self.audio, Some(Ok(audio)) if audio.is_finished());
            let new_playing = self
                .audio
                .as_ref()
                .and_then(|a| a.as_ref().ok())
                .and_then(|a| a.playing());
            if let Some(new) = new_playing {
                if new != turn {
                    self.transport = Transport::Playing(new);
                    self.select(new);
                    let visible = self.visible_indices();
                    let target = self
                        .episode
                        .as_ref()
                        .and_then(|e| advance_target(e, &visible, turn));
                    if Some(new) != target {
                        if let Some(target) = target {
                            self.start_audio(target);
                        } else {
                            self.stop_audio();
                        }
                    }
                } else if self.preferences.auto_advance && self.preferences.gapless {
                    let queued_after = self
                        .audio
                        .as_ref()
                        .and_then(|a| a.as_ref().ok())
                        .is_some_and(|a| a.queued_after_current());
                    if !queued_after {
                        let visible = self.visible_indices();
                        let target = self
                            .episode
                            .as_ref()
                            .and_then(|e| advance_target(e, &visible, turn));
                        if let Some(next) = target {
                            let wavs = self
                                .episode
                                .as_ref()
                                .and_then(|e| e.turns.get(next))
                                .map(|t| t.wav_paths.clone());
                            if let (Some(wavs), Some(Ok(audio))) = (wavs, self.audio.as_mut()) {
                                let _ = audio.queue_next(next, &wavs);
                            }
                        }
                    }
                }
            }
            if finished {
                self.on_playback_finished(turn);
            }
        }
        if matches!(self.transport, Transport::Playing(_)) {
            ctx.request_repaint_after(REPLAY_TICK);
        } else if let Some(until) = self.review_run.as_ref().and_then(|run| run.gap_until) {
            ctx.request_repaint_after(until.saturating_duration_since(Instant::now()));
        }
    }
    fn capture_logic(&mut self, ctx: &egui::Context) {
        // Keep the window visible/focused while frames is still 0 (loading). Do not
        // schedule a keep-alive tick here: `has_requested_repaint` treats delayed
        // ticks as pending and would prevent Settling from ever going quiet.
        if self.capture.as_ref().is_some_and(|cap| cap.frames == 0) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        if self.capture.is_some()
            && self.pending.is_none()
            && let Some((path, error)) = &self.error
        {
            capture::fail(&format!("could not open {}: {error}", path.display()));
        }
        if let Some(message) = self.select_error.take() {
            if self.capture.is_some() {
                capture::fail(&message);
            }
            eprintln!("scriptcast-ui: {message}");
        }
        if self.jobs.busy()
            || self.editing.loading()
            || self.editing.capture_open
            || self.jobs.auto_run.is_some()
            || self.jobs.auto_confirm.is_some()
            || self.pending.is_some()
        {
            if let Some(cap) = &mut self.capture {
                cap.deadline = Instant::now() + capture::TIMEOUT;
            }
            ctx.request_repaint_after(capture::TICK);
            return;
        }
        let Some(cap) = &mut self.capture else {
            return;
        };
        if Instant::now() >= cap.deadline {
            capture::fail(&format!(
                "timed out after {} s while {}",
                capture::TIMEOUT.as_secs(),
                cap.phase.describe(cap.frames)
            ));
        }
        let mut received = None;
        ctx.input(|input| {
            for event in &input.events {
                if let egui::Event::Screenshot {
                    image, user_data, ..
                } = event
                    && user_data.data.is_none()
                {
                    received = Some(Arc::clone(image));
                }
            }
        });
        if let Some(image) = received {
            match capture::write_png(&cap.path, &image) {
                Ok(()) => {
                    println!(
                        "screenshot: {} {}x{}",
                        cap.path.display(),
                        image.width(),
                        image.height()
                    );
                    dictate::shutdown();
                    std::process::exit(0);
                }
                Err(message) => capture::fail(&message),
            }
        }
        if cap.phase == capture::Phase::Loading && self.pending.is_none() {
            if let Some((path, error)) = &self.error {
                capture::fail(&format!("could not open {}: {error}", path.display()));
            }
            if self.pending_select.is_some() {
                capture::fail("--select needs an episode, but none was loaded");
            }
            cap.phase = capture::Phase::Settling;
            cap.quiet_since = Instant::now();
            // Copy the flags out so the play calls can take `&mut self`.
            let (play, at, simulate_loss) = (cap.play, cap.at, cap.simulate_device_loss);
            if play {
                // Play the selected turn, seek, then optionally inject the
                // device loss through the same channel real errors use.
                self.play_selected();
                if matches!(self.transport, Transport::Playing(_))
                    && let Some(Ok(audio)) = self.audio.as_mut()
                {
                    if at > Duration::ZERO {
                        audio.seek(at);
                    }
                    if simulate_loss {
                        audio.simulate_device_loss_for_capture(
                            "simulated output device loss (cpal StreamError::DeviceNotAvailable)",
                        );
                    }
                }
            }
        }
    }
    fn capture_settle(&mut self, ctx: &egui::Context) {
        if self.project.pending.is_some()
            || self.project.media_pending.is_some()
            || self.project.saving.is_some()
            || self.jobs.busy()
            || self.editing.loading()
            || self.editing.capture_open
            || self.jobs.auto_run.is_some()
            || self.jobs.auto_confirm.is_some()
            || self.pending.is_some()
        {
            if let Some(cap) = &mut self.capture {
                cap.deadline = Instant::now() + capture::TIMEOUT;
            }
            ctx.request_repaint_after(capture::TICK);
            return;
        }
        let Some(cap) = &mut self.capture else {
            return;
        };
        // Requests made during this frame (scroll reveals, finished icon loads)
        // mean the UI is still moving; only an idle frame advances the clock.
        let repaint_pending = ctx.has_requested_repaint();
        if cap.phase == capture::Phase::Settling {
            cap.frames += 1;
            // A view that re-targets its scroll each frame would never settle.
            ctx.all_styles_mut(|style| {
                style.scroll_animation = egui::style::ScrollAnimation::none();
            });
            if repaint_pending {
                cap.quiet_since = Instant::now();
            }
            // While playing, the 50 ms progress repaint never goes quiet, so
            // play runs use the position/card condition instead of the quiet
            // window (icon loads finish well inside the 200 ms audio advance).
            // Terminal states (Missing audio or Unavailable device card) must
            // still be captured; a turn that never started is a failure, not
            // a picture. Field-wise borrows keep `cap` usable throughout.
            let ready = if cap.play {
                if cap.frames < capture::MIN_FRAMES {
                    false
                } else if self.device_error.is_some() || self.missing_audio_card {
                    true
                } else {
                    match (self.transport, &self.audio) {
                        (Transport::Playing(_), Some(Ok(audio))) => {
                            cap.play_started = true;
                            audio.position() >= cap.at + Duration::from_millis(200)
                        }
                        _ if cap.play_started => true,
                        _ => capture::fail(&format!(
                            "--play could not start playback: {}",
                            self.audio_notice
                                .as_deref()
                                .unwrap_or("no audio output is available")
                        )),
                    }
                }
            } else {
                cap.frames >= capture::MIN_FRAMES
                    && !repaint_pending
                    && cap.quiet_since.elapsed() >= capture::QUIET
            };
            if ready {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                cap.phase = capture::Phase::Requested;
                cap.requested_at = Instant::now();
            }
        } else if cap.phase == capture::Phase::Requested
            && cap.requested_at.elapsed() >= Duration::from_secs(1)
        {
            // The screenshot action is only drained on frames the OS reports
            // as visible (eframe glow_integration.rs); a request issued before
            // the window became visible would wait forever, so re-request.
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            cap.requested_at = Instant::now();
        }
        ctx.request_repaint_after(capture::TICK);
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| {
            i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::O,
            )
        }) {
            self.project.picker = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Semicolon)) {
            self.open_project_data(ctx);
        }
        if self.project.data_open {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.request_close_project_data();
            }
            return;
        }
        // Hold-N dictation keeps running while the composer is open, so it comes
        // before the early return below.
        if self.notes.holding() {
            let down = ctx.input(|i| i.key_down(egui::Key::N));
            if down {
                // A held key repeats; none of that may type "n" into the note.
                ctx.input_mut(|i| drop_held_n(&mut i.events));
            }
            self.notes.hold_tick(down, ctx);
        }
        if self.notes.composer_open() {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::N)) {
            self.show_new_episode(None);
        }
        let editor_focused = ctx.memory(|m| m.has_focus(editing::editor_id()));
        let dialog = self.phase.new_open
            || self.phase.pipeline_open
            || self.phase.quit_alert
            || self.settings_open
            || self.pair_open
            || self.discrepancy_open
            || self.jobs.confirmation.is_some()
            || self.jobs.restore.is_some()
            || self.editing.pending_selection.is_some()
            || self.find.confirmation.is_some()
            || self.editing.k.delete.is_some()
            || self.editing.k.retime.is_some();
        if !dialog
            && self.editing.k.new_turn.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
        {
            self.save_new_turn(ctx);
        }
        if editor_focused && self.preferences.edit_mode == editing::EditMode::Row {
            if !dialog
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
            {
                self.save_draft(ctx);
            }
            if !dialog && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.editing.cancel();
                ctx.memory_mut(|m| m.surrender_focus(editing::editor_id()));
            }
            return;
        }
        if !dialog && self.editing.draft.is_some() {
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)
                    || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
            }) {
                self.save_draft(ctx);
            }
            if editor_focused
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.editing.cancel();
                ctx.memory_mut(|m| m.surrender_focus(editing::editor_id()));
                return;
            }
        }
        if !editor_focused && !dialog {
            self.find_shortcuts(ctx);
        }
        if editing::suppress_shortcuts(editor_focused, ctx.text_edit_focused(), dialog) {
            return;
        }
        if ctx.text_edit_focused() {
            return;
        }
        if self.review_run.is_some() {
            let (verify, next, previous, pause, replay, note, escape) = ctx.input_mut(|input| {
                (
                    input.consume_key(egui::Modifiers::NONE, egui::Key::V)
                        || input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::R),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::N),
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                )
            });
            if escape {
                self.leave_review_run(ctx);
                return;
            }
            if verify {
                let turn = self.review_run.as_ref().and_then(|run| run.current());
                if let Some(turn) = turn
                    && self.verify_turn(turn)
                {
                    let next = self.review_run.as_mut().and_then(|run| run.next());
                    if let Some(next) = next {
                        self.stop_audio();
                        self.select(next);
                        if let Some(run) = self.review_run.as_mut() {
                            run.begin_gap(Instant::now());
                        }
                    } else {
                        self.stop_audio();
                        if let Some(run) = self.review_run.as_mut() {
                            run.complete = true;
                        }
                    }
                }
            } else if next {
                self.review_move(1, true);
            } else if previous {
                self.review_move(-1, true);
            } else if pause {
                self.play_selected();
            } else if replay {
                self.review_move(0, true);
            } else if note {
                self.open_note_composer(ctx);
                self.notes.hold_begin();
                ctx.input_mut(|input| drop_held_n(&mut input.events));
            }
            return;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::V))
            && let Some(turn) = self.selected
            && self.review_flags().get(turn).copied().unwrap_or(false)
        {
            self.verify_turn(turn);
        }
        let (fullscreen, sounds_right, heard) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::F),
                input.consume_key(egui::Modifiers::NONE, egui::Key::G),
                input.consume_key(egui::Modifiers::NONE, egui::Key::H),
            )
        });
        if fullscreen
            && self.selected.is_none()
            && !self.picture_fullscreen
            && self.episode.as_ref().is_some_and(|e| !e.turns.is_empty())
        {
            // Nothing selected yet: full screen the first turn's picture.
            let start = self.transport.turn().unwrap_or(0);
            self.select(start);
        }
        if fullscreen && (self.picture_fullscreen || self.selected.is_some()) {
            self.set_picture_fullscreen(ctx, !self.picture_fullscreen);
        }
        if sounds_right
            && let Some(turn) = self.selected
            && self.episode.as_ref().is_some_and(|episode| {
                episode.turns[turn].verification == V::Failed
                    && !episode.turns[turn].wav_paths.is_empty()
            })
        {
            self.record_human_verdict(turn, crate::human_verdicts::Verdict::SoundsRight, None);
        }
        if heard
            && let Some(turn) = self.selected
            && self
                .episode
                .as_ref()
                .is_some_and(|episode| !episode.turns[turn].wav_paths.is_empty())
        {
            self.start_human_heard(turn, false, ctx);
        }
        let (toggle_notes, add_note) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::SHIFT, egui::Key::N),
                i.consume_key(egui::Modifiers::NONE, egui::Key::N),
            )
        });
        if toggle_notes {
            self.preferences.inspector_hidden =
                self.jobs.mode == Some(InspectorMode::Notes) && !self.preferences.inspector_hidden;
            self.jobs.mode = Some(InspectorMode::Notes);
        }
        if add_note
            && !self.notes.holding()
            && note_shortcut_allowed(ctx.text_edit_focused(), dialog)
        {
            self.open_note_composer(ctx);
            self.notes.hold_begin();
            // This press's own "n" character is still in the frame's events.
            ctx.input_mut(|i| drop_held_n(&mut i.events));
        }
        self.structure_shortcuts(ctx);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::J)) {
            self.preferences.inspector_hidden = false;
            self.jobs.mode = Some(InspectorMode::Jobs);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.settings_open = true;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::E))
            && let Some(row) = self.selected
        {
            self.open_editor(row);
        }
        if !self.discrepancy_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::D))
        {
            self.open_discrepancy_review();
        }
        if self.discrepancy_open {
            let (prev, next, save_decision) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::OpenBracket),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::CloseBracket),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter),
                )
            });
            let n = self.discrepancy_cards().len();
            if prev {
                self.discrepancy_card =
                    crate::discrepancy::select_delta(self.discrepancy_card, n, -1);
            }
            if next {
                self.discrepancy_card =
                    crate::discrepancy::select_delta(self.discrepancy_card, n, 1);
            }
            if save_decision {
                self.save_discrepancy_decision(ctx);
            }
        }
        let (open, reload, search, up, down, escape, space) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::O),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::R),
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::F),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Space),
            )
        });
        if open {
            self.pick(ctx);
        }
        if reload {
            self.reload(ctx);
        }
        if search {
            self.focus_search = true;
            self.jobs.mode = Some(InspectorMode::SelectedTurn);
        }
        if escape {
            if self.notes.composer_open() && self.picture_fullscreen {
                // The composer is on top of the full-screen picture; close it first.
                self.notes.cancel_composer();
            } else if self.human_heard.is_some() {
                self.human_heard = None;
            } else if self.picture_fullscreen {
                self.set_picture_fullscreen(ctx, false);
            } else if self.pair_open {
                self.pair_open = false;
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.discrepancy_open {
                self.close_discrepancy_review();
            } else {
                self.pending = None;
                self.error = None;
                self.missing_audio_card = false;
                self.device_card_dismissed = true;
                if esc_action(self.transport).1 == EscAction::Stop {
                    self.stop_audio();
                }
            }
        }
        if space {
            self.play_selected();
        }
        if (up || down) && self.episode.is_some() {
            let visible: Vec<_> = self
                .find_visibility()
                .iter()
                .enumerate()
                .filter_map(|(i, v)| v.then_some(i))
                .collect();
            if !visible.is_empty() {
                let position = self
                    .selected
                    .and_then(|s| visible.iter().position(|i| *i == s));
                let next = match position {
                    Some(i) if up => i.saturating_sub(1),
                    Some(i) => (i + 1).min(visible.len() - 1),
                    None if up => visible.len() - 1,
                    None => 0,
                };
                let next = visible[next];
                self.select(next);
            }
        }
    }
    fn header(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        view::rule(ui, rect);
        let mut ui = ui.new_child(
            UiBuilder::new()
                .max_rect(view::inset(rect, t::SPACE_16, 0.0))
                .layout(Layout::left_to_right(Align::Center)),
        );
        ui.spacing_mut().item_spacing.x = t::SPACE_12;
        ui.add(
            egui::Image::new(t::icon("audio-lines-22-accent")).fit_to_exact_size(vec2(22.0, 22.0)),
        );
        ui.label(t::heading("scriptCast", t::BODY));
        let mut reload = false;
        let mut open = false;
        let mut live = false;
        let mut logic = false;
        let mut final_cut = false;
        let mut review_changes = false;
        let review_count = self
            .review_flags()
            .into_iter()
            .filter(|needs| *needs)
            .count();
        let export = self
            .export_command
            .clone()
            .unwrap_or_else(|| Err("Resolving CLI commands…".into()));
        let logic_reason = if self.logic_task.is_some() {
            Some("Preparing for Logic…".into())
        } else {
            daw::logic_disabled_reason(self.episode.as_ref(), &export)
        };
        let final_cut_reason = if self.final_cut_task.is_some() {
            Some("Preparing for Final Cut Pro…".into())
        } else {
            daw::final_cut_disabled_reason(self.episode.as_ref(), &export)
        };
        let live_reason = if self.live_task.is_some() {
            Some("Opening in Live…".into())
        } else {
            daw::live_disabled_reason(self.episode.as_ref())
        };
        let remaining = ui.available_rect_before_wrap();
        let mut actions = ui.new_child(
            UiBuilder::new()
                .id_salt("header_actions")
                .max_rect(remaining)
                .layout(Layout::right_to_left(Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = t::SPACE_18;
        actions.style_mut().visuals.button_frame = false;
        if t::icon_button(&mut actions, "settings-16-text", true)
            .on_hover_text("Settings")
            .clicked()
            || self.jobs.configure
        {
            self.settings_open = true;
            self.jobs.configure = false;
        }
        actions.menu_button("Episode", |ui| {
            if ui.button("Open episode…").clicked() {
                open = true;
                ui.close();
            }
            if ui.button("Reload").clicked() {
                reload = true;
                ui.close();
            }
            if ui.button("Open Project…").clicked() {
                self.project.picker = true;
                ui.close();
            }
            if ui.button("New Episode…").clicked() {
                self.show_new_episode(None);
                ui.close();
            }
            if ui.button("Project Data…").clicked() {
                self.open_project_data(ui.ctx());
                ui.close();
            }
            if ui.button("Finish Episode…").clicked() {
                self.phase.pipeline_open = true;
                ui.close();
            }
            if ui.button("Find outliers").clicked() {
                self.open_outliers();
                ui.close();
            }
            if ui
                .add_enabled(
                    review_count > 0,
                    egui::Button::new(format!("Review changes ({review_count})")),
                )
                .on_disabled_hover_text("No turns need review")
                .clicked()
            {
                review_changes = true;
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(live_reason.is_none(), egui::Button::new("Open in Live"))
                .on_disabled_hover_text(live_reason.as_deref().unwrap_or(""))
                .clicked()
            {
                live = true;
                ui.close();
            }
            if ui
                .add_enabled(logic_reason.is_none(), egui::Button::new("Open in Logic"))
                .on_disabled_hover_text(logic_reason.as_deref().unwrap_or(""))
                .clicked()
            {
                logic = true;
                ui.close();
            }
            if ui
                .add_enabled(
                    final_cut_reason.is_none(),
                    egui::Button::new("Open in Final Cut Pro"),
                )
                .on_disabled_hover_text(final_cut_reason.as_deref().unwrap_or(""))
                .on_hover_text("Audio lanes and the video runs, as an FCPXML timeline")
                .clicked()
            {
                final_cut = true;
                ui.close();
            }
            if ui.button("Pair iPad…").clicked() {
                self.open_pair();
                ui.close();
            }
            if self.preferences.show_ai {
                ui.checkbox(&mut self.ai.expanded, "AI sidebar");
            }
            ui.checkbox(
                &mut self.preferences.inspector_hidden,
                "Hide selected-turn column",
            );
            editing::mode_toggle(ui, &mut self.preferences.edit_mode);
        });
        if rect.width() >= 1200.0 {
            if actions.button("Pair").clicked() {
                self.open_pair();
            }
            logic |= actions
                .add_enabled(logic_reason.is_none(), egui::Button::new("Logic"))
                .clicked();
            final_cut |= actions
                .add_enabled(final_cut_reason.is_none(), egui::Button::new("Final Cut"))
                .on_disabled_hover_text(final_cut_reason.as_deref().unwrap_or(""))
                .on_hover_text("Open the audio lanes and video runs in Final Cut Pro")
                .clicked();
            live |= actions
                .add_enabled(live_reason.is_none(), egui::Button::new("Live"))
                .clicked();
        }
        reload |= actions
            .add_enabled(self.pending.is_none(), egui::Button::new("Reload"))
            .clicked();
        review_changes |= actions
            .add_enabled(
                review_count > 0,
                egui::Button::new(format!("Review changes {review_count}")),
            )
            .on_disabled_hover_text("No turns need review")
            .clicked();
        if self
            .review_undo
            .as_ref()
            .is_some_and(|undo| Instant::now() < undo.until)
            && actions.button("Undo verify").clicked()
        {
            self.undo_review();
        }
        open |= actions.button("Open").clicked();
        if self.preferences.show_ai && actions.button("AI").clicked() {
            self.ai.expanded = !self.ai.expanded;
        }
        if review_changes {
            self.start_review_run(ui.ctx());
        }
        let identity = Rect::from_min_max(
            remaining.min,
            pos2(
                (actions.min_rect().left() - 12.0).max(remaining.left()),
                remaining.bottom(),
            ),
        );
        if let Some(e) = &self.episode {
            let name_width = (t::text_width(&ui, &e.manifest.episode_id, t::bold(t::BODY)) + 20.0)
                .min(identity.width());
            let title = Rect::from_min_size(identity.min, vec2(name_width, identity.height()));
            view::line(
                &ui,
                title,
                &e.manifest.episode_id,
                t::bold(t::BODY),
                t::text_primary(),
            );
            let metadata = format!(
                "{} turns · {} · {} kHz · {}",
                e.turns.len(),
                view::time(e.turns.last().map_or(0, |turn| turn.end_ms)),
                e.manifest.sample_rate as f64 / 1000.0,
                e.manifest.engine
            );
            let meta = Rect::from_min_max(title.right_top(), identity.max);
            view::line(&ui, meta, &metadata, t::mono(t::CAPTION), t::text_muted());
            ui.interact(identity, ui.id().with("metadata"), Sense::hover())
                .on_hover_text(format!(
                    "{metadata}\nRendered {}\n{}",
                    rendered_when(e.rendered_at.as_deref().unwrap_or("unknown")),
                    e.warnings.join("\n")
                ));
        }
        let ctx = ui.ctx().clone();
        if live && let Some(path) = self.episode.as_ref().and_then(daw::live_target) {
            self.daw_notice = Some(Ok(format!("Opening {} in Live", daw::filename(&path))));
            self.live_task = Some(DawTask::live(path, ctx.clone()));
        }
        if logic && let Some(episode) = &self.episode {
            self.daw_notice = Some(Ok(if daw::fcpxml_is_fresh(episode) {
                "Opening in Logic…".into()
            } else {
                format!("Writing {}…", daw::filename(&daw::fcpxml_path(episode)))
            }));
            self.logic_task = Some(DawTask::logic(
                episode,
                export,
                daw::logic_command,
                ctx.clone(),
            ));
        }
        if final_cut && let Some(episode) = &self.episode {
            self.daw_notice = Some(Ok(format!(
                "Writing {} (audio and video)…",
                daw::filename(&daw::final_cut_path(episode))
            )));
            self.final_cut_task = Some(DawTask::final_cut(
                episode,
                self.export_command
                    .clone()
                    .unwrap_or_else(|| Err("Resolving CLI commands…".into())),
                daw::final_cut_command,
                ctx.clone(),
            ));
        }
        if reload {
            self.reload(&ctx);
        }
        if open {
            self.pick(&ctx);
        }
    }
    fn empty(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let width = t::EMPTY_LEFT + t::EMPTY_RIGHT + t::EMPTY_GAP * 2.0 + t::BORDER;
        let x = rect.center().x - width / 2.0;
        let left_height = empty_left_height(ui);
        let right_height = self.empty_right_height(ui);
        // Content height, centred vertically; an inner scroll only appears when
        // the window is shorter than the column's content.
        let height = left_height
            .max(right_height)
            .min((rect.height() - t::SPACE_20 * 2.0).max(t::SPACE_20));
        let top = rect.center().y - height / 2.0;
        let left = Rect::from_min_size(pos2(x, top), vec2(t::EMPTY_LEFT, height));
        let divider = Rect::from_min_size(
            pos2(left.right() + t::EMPTY_GAP, top),
            vec2(t::BORDER, height),
        );
        ui.painter().rect_filled(divider, 0, t::border_default());
        let right = Rect::from_min_size(
            pos2(divider.right() + t::EMPTY_GAP, top),
            vec2(t::EMPTY_RIGHT, height),
        );
        let mut open = false;
        let mut new = false;
        let mut left_ui = view::region(ui, "empty_guidance", left, t::bg_window());
        if left_height > height {
            egui::ScrollArea::vertical()
                .id_salt("empty_guidance_scroll")
                .auto_shrink([false, false])
                .show(&mut left_ui, |ui| open |= empty_left(ui, &mut new));
        } else {
            open |= empty_left(&mut left_ui, &mut new);
        }
        if new {
            self.show_new_episode(None);
        }
        let mut path = None;
        let mut right_ui = view::region(ui, "recent_episodes", right, t::bg_window());
        if right_height > height {
            egui::ScrollArea::vertical()
                .id_salt("recent_scroll")
                .auto_shrink([false, false])
                .show(&mut right_ui, |ui| {
                    let (open_dir, selected) = self.empty_right(ui);
                    open |= open_dir;
                    path = selected;
                });
        } else {
            let (open_dir, selected) = self.empty_right(&mut right_ui);
            open |= open_dir;
            path = selected;
        }
        let ctx = ui.ctx().clone();
        if open {
            self.pick(&ctx);
        }
        if let Some(path) = path {
            self.open(path, &ctx);
        }
    }
    /// Content height of the recent-episodes column; mirrors `empty_right`.
    fn empty_right_height(&self, ui: &Ui) -> f32 {
        // The heading row shares a line with the "Open directory ↗" link, an
        // interactive widget, so it can grow to the theme's interact height.
        let mut height = t::line_height(ui, t::bold(t::TEXT_13)).max(t::BUTTON_HEIGHT)
            + t::SPACE_6
            + t::SPACE_12;
        if self.preferences.recent.is_empty() {
            height += t::wrapped_height(
                ui,
                "No recent episodes yet.",
                t::font(t::BODY),
                t::EMPTY_RIGHT,
            );
        } else {
            let rows = self.preferences.recent.len() as f32;
            height += rows * t::EPISODE_HEADER_HEIGHT + (rows - 1.0) * t::SPACE_6;
        }
        height
            + t::SPACE_6
            + t::SPACE_16
            + t::wrapped_height(ui, LOCAL_FILES_NOTE, t::font(t::CAPTION), t::EMPTY_RIGHT)
    }
    /// Right column of the empty workspace. Returns (open-directory clicked,
    /// selected recent path).
    fn empty_right(&self, ui: &mut Ui) -> (bool, Option<PathBuf>) {
        let mut open = false;
        let mut path = None;
        ui.horizontal(|ui| {
            ui.label(t::heading("Recent episodes", t::TEXT_13));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .link(t::text("Open directory ↗", t::SECONDARY, t::text_subtle()))
                    .clicked()
                {
                    open = true;
                }
            });
        });
        ui.add_space(t::SPACE_12);
        if self.preferences.recent.is_empty() {
            ui.label(t::text("No recent episodes yet.", t::BODY, t::text_muted()));
        }
        for recent in &self.preferences.recent {
            let (row, response) = ui.allocate_exact_size(
                vec2(ui.available_width(), t::EPISODE_HEADER_HEIGHT),
                Sense::click(),
            );
            let title = Rect::from_min_size(row.min, vec2(row.width(), t::SPACE_22));
            let meta = title.translate(vec2(0.0, t::SPACE_22 + t::SPACE_5));
            let path_rect = meta.translate(vec2(0.0, t::SPACE_22));
            view::line(
                ui,
                title,
                &recent.id,
                t::font(t::TEXT_14),
                t::text_primary(),
            );
            view::line(
                ui,
                meta,
                &format!(
                    "{} · {} turns · {}",
                    opened_when(recent.opened),
                    recent.turns,
                    view::duration(recent.total_ms)
                ),
                t::font(t::BODY),
                t::text_muted(),
            );
            view::line(
                ui,
                path_rect,
                &recent.path.display().to_string(),
                t::mono(t::CAPTION),
                t::text_subtle(),
            );
            view::rule(ui, row);
            if response
                .on_hover_text(recent.path.display().to_string())
                .clicked()
            {
                path = Some(recent.path.clone());
            }
        }
        ui.add_space(t::SPACE_16);
        ui.label(t::text(LOCAL_FILES_NOTE, t::CAPTION, t::text_muted()));
        (open, path)
    }
    fn playback(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        ui.painter().line_segment(
            [rect.left_top(), rect.right_top()],
            egui::Stroke::new(t::BORDER, t::border_default()),
        );
        self.refresh_selected_media();
        let audio_ok = matches!(&self.audio, Some(Ok(_)));
        // The bar (except the device menu) is disabled at 45% when nothing is
        // selected or there is no usable audio; a lost device disables it too.
        let live = self.episode.is_some()
            && self.selected.is_some()
            && audio_ok
            && self.device_error.is_none();
        let playing_turn = self.transport.turn();
        let shown = playing_turn.or(self.selected).and_then(|i| {
            let e = self.episode.as_ref()?;
            let turn = e.turns.get(i)?;
            Some((turn.index, e.speakers[turn.speaker_idx].name.clone()))
        });
        let position_ms = match self.transport {
            Transport::Playing(_) | Transport::Paused(_) => {
                let audio = self.audio.as_ref().and_then(|r| r.as_ref().ok());
                audio.map_or(0, |a| a.position().as_millis() as u64)
            }
            Transport::Idle => 0,
        };
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(view::inset(rect, t::SPACE_20, 0.0))
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = t::SPACE_18;
        let mut play_clicked = false;
        let mut stop_clicked = false;
        let mut previous_clicked = false;
        let mut next_clicked = false;
        let note_clicked;
        let mut chosen_device: Option<String> = None;
        bar.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = t::SPACE_7;
            let playing = matches!(self.transport, Transport::Playing(_));
            let (label, icon) = if playing {
                ("Pause", "pause-16-on-accent")
            } else {
                ("Play", "play-16-on-accent")
            };
            previous_clicked =
                t::secondary_button(ui, "", Some("skip-back-16-text"), self.selected.is_some())
                    .on_hover_text("Previous turn")
                    .clicked();
            play_clicked = t::primary_button(ui, label, Some(icon), live).clicked();
            stop_clicked =
                t::secondary_button(ui, "Stop", Some("square-16-text"), playing_turn.is_some())
                    .clicked();
            next_clicked = t::secondary_button(
                ui,
                "",
                Some("skip-forward-16-text"),
                self.selected.is_some(),
            )
            .on_hover_text("Next turn")
            .clicked();
        });
        let (label, position) = match &shown {
            Some((index, name)) => (
                format!(
                    "Turn {index:03} · {name}{}",
                    if matches!(self.transport, Transport::Paused(_)) {
                        " · Paused"
                    } else {
                        ""
                    }
                ),
                self.episode.as_ref().map_or_else(String::new, |episode| {
                    let start = playing_turn
                        .or(self.selected)
                        .and_then(|i| episode.turns.get(i))
                        .map_or(0, |turn| turn.start_ms);
                    format!(
                        "{} / {}",
                        view::time(start + position_ms),
                        view::duration(episode.total_ms)
                    )
                }),
            ),
            None => ("Select a turn to audition".into(), "00:00.000 / —".into()),
        };
        let current_width = t::PLAYBACK_CURRENT_AUDIO_WIDTH
            .max(t::text_width(&bar, label.as_str(), t::font(t::BODY)))
            .max(t::text_width(&bar, position.as_str(), t::mono(t::TEXT_18)));
        let (current, _) = bar.allocate_exact_size(
            vec2(current_width, t::BUTTON_HEIGHT + t::SPACE_12),
            Sense::hover(),
        );
        let top = Rect::from_min_size(current.min, vec2(current.width(), current.height() / 2.0));
        view::line(&bar, top, &label, t::font(t::BODY), t::text_primary());
        view::line(
            &bar,
            top.translate(vec2(0.0, top.height())),
            &position,
            t::mono(t::TEXT_18),
            t::text_primary(),
        );
        let remaining = bar.available_rect_before_wrap();
        let mut options = bar.new_child(
            UiBuilder::new()
                .max_rect(remaining)
                .layout(Layout::right_to_left(Align::Center)),
        );
        options.spacing_mut().item_spacing.x = t::SPACE_12;
        note_clicked = options
            .add_enabled(
                self.selected.is_some(),
                egui::Button::new(
                    egui::RichText::new("Note at playhead  N")
                        .font(t::bold(t::BODY))
                        .color(t::bg_window()),
                )
                .fill(t::note())
                .min_size(vec2(0.0, t::BUTTON_HEIGHT)),
            )
            .clicked();
        if t::secondary_button(&mut options, "Fit", None, self.episode.is_some()).clicked() {
            if let Some(episode) = &self.episode {
                self.timeline.fit(episode.total_ms);
            }
        }
        if t::secondary_button(&mut options, "+", None, self.episode.is_some()).clicked() {
            if let Some(episode) = &self.episode {
                self.timeline.zoom(1.5, episode.total_ms);
            }
        }
        if t::secondary_button(&mut options, "−", None, self.episode.is_some()).clicked() {
            if let Some(episode) = &self.episode {
                self.timeline.zoom(1.0 / 1.5, episode.total_ms);
            }
        }
        // The output device menu stays enabled even when the rest of the bar
        // is disabled, so a lost device can be recovered from here too. On a
        // narrow bar both audio settings share one menu so nothing overlaps.
        let current_device = match &self.audio {
            Some(Ok(audio)) => audio.device_name().to_string(),
            Some(Err(_)) | None => "No output".to_string(),
        };
        let mut auto = self.preferences.auto_advance;
        let auto_label = || {
            egui::RichText::new("Auto-advance")
                .font(t::font(t::BODY))
                .color(t::text_muted())
        };
        if remaining.width() < t::PLAYBACK_OPTIONS_FULL_WIDTH {
            let menu = options.menu_button(t::text("Audio", t::BODY, t::text_muted()), |ui| {
                ui.add_enabled(live, egui::Checkbox::new(&mut auto, auto_label()));
                ui.separator();
                if self.device_list.is_empty() {
                    ui.label(t::text(
                        "No output devices found",
                        t::SECONDARY,
                        t::text_muted(),
                    ));
                }
                for name in &self.device_list {
                    if ui.selectable_label(*name == current_device, name).clicked() {
                        chosen_device = Some(name.clone());
                    }
                }
            });
            if menu.response.clicked() {
                self.device_list = AudioOut::outputs();
            }
        } else {
            let combo = egui::ComboBox::from_id_salt("output_device")
                .selected_text(t::text(
                    current_device.clone(),
                    t::SECONDARY,
                    t::text_muted(),
                ))
                .show_ui(&mut options, |ui| {
                    if self.device_list.is_empty() {
                        ui.label(t::text(
                            "No output devices found",
                            t::SECONDARY,
                            t::text_muted(),
                        ));
                    }
                    for name in &self.device_list {
                        if ui.selectable_label(*name == current_device, name).clicked() {
                            chosen_device = Some(name.clone());
                        }
                    }
                });
            if combo.response.clicked() {
                self.device_list = AudioOut::outputs();
            }
            options.add_enabled(live, egui::Checkbox::new(&mut auto, auto_label()));
        }
        self.preferences.auto_advance = auto;
        let _ = remaining;
        if previous_clicked
            && let Some(selected) = self.selected
            && selected > 0
        {
            self.select(selected - 1);
        }
        if next_clicked
            && let (Some(selected), Some(episode)) = (self.selected, self.episode.as_ref())
            && selected + 1 < episode.turns.len()
        {
            self.select(selected + 1);
        }
        if play_clicked {
            self.play_selected();
        }
        if stop_clicked {
            self.stop_audio();
        }
        if note_clicked {
            self.open_note_composer(ui.ctx());
        }
        if let Some(name) = chosen_device {
            self.choose_device(name);
        }
    }
    fn status(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let fraction = self.render_progress().map(|progress| {
            if progress.total == 0 {
                0.0
            } else {
                (progress.n as f32 / progress.total as f32).clamp(0.0, 1.0)
            }
        });
        let bar_h = if fraction.is_some() {
            t::PROGRESS_HEIGHT
        } else {
            0.0
        };
        let rect = view::inset(
            Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - bar_h)),
            t::SPACE_20,
            0.0,
        );
        let failure_message = self.jobs.failure.as_ref().map(|f| f.message.clone());
        let retime_message = self.retime_banner.as_ref().map(|(text, _)| text.clone());
        let status = if let Some(message) = &failure_message {
            message.clone()
        } else if let Some(message) = &retime_message {
            message.clone()
        } else if let Some(status) = self.phase_status() {
            status
        } else if self.discrepancy_open {
            "[ Previous difference ] Next difference Space Play/pause · Cmd+Return Save decision"
                .into()
        } else if self.jobs.confirmation.is_some() || self.jobs.restore.is_some() {
            "Awaiting confirmation · no job has started".into()
        } else if let Some(notice) = &self.editing.notice {
            notice.clone()
        } else if let Some(notice) = &self.jobs.notice {
            notice.clone()
        } else if let Some(notice) = &self.daw_notice {
            match notice {
                Ok(message) | Err(message) => message.clone(),
            }
        } else if let Some(turn) = self.transport.turn() {
            let index = self
                .episode
                .as_ref()
                .and_then(|e| e.turns.get(turn))
                .map(|t| t.index)
                .unwrap_or(turn);
            let verb = match self.transport {
                Transport::Playing(_) => "Playing",
                Transport::Paused(_) => "Paused",
                Transport::Idle => unreachable!(),
            };
            format!("{verb} turn {index:03} · selected in timeline and table")
        } else if self.pending.is_some() {
            "Loading episode…".into()
        } else if self.error.is_some() {
            "Couldn’t open episode · see error details".into()
        } else if self.episode.is_some() && self.device_error.is_some() {
            self.audio_notice
                .clone()
                .unwrap_or_else(|| "Output device lost".into())
        } else if let Some(e) = &self.episode {
            let ready = format!(
                "Ready · {} turns · {} passed · {} failed · {} not verified · {} missing audio{}",
                e.turns.len(),
                e.count(V::Passed),
                e.count(V::Failed),
                e.count(V::NotVerified),
                e.count(V::MissingAudio),
                if e.script_in_sync == Some(false) {
                    " · Script changed since render"
                } else {
                    ""
                }
            );
            match &self.audio_notice {
                Some(notice) => format!("{ready} · {notice}"),
                None => ready,
            }
        } else if let Some(notice) = &self.audio_notice {
            notice.clone()
        } else {
            "No episode open".into()
        };
        let mut row = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Center)),
        );
        if failure_message.is_some() {
            if row
                .add(egui::Button::new(t::text(
                    "Dismiss",
                    t::CAPTION,
                    t::text_primary(),
                )))
                .clicked()
            {
                self.jobs.failure = None;
            }
            if row
                .add(egui::Button::new(t::text(
                    "Show log",
                    t::CAPTION,
                    t::text_primary(),
                )))
                .clicked()
                && let Some(failure) = self.jobs.failure.as_mut()
            {
                failure.show_log = true;
            }
        }
        if retime_message.is_some() && failure_message.is_none() {
            if row
                .add(egui::Button::new(t::text(
                    "Dismiss",
                    t::CAPTION,
                    t::text_primary(),
                )))
                .clicked()
            {
                self.retime_banner = None;
            }
            if row
                .add(egui::Button::new(t::text(
                    "Undo",
                    t::CAPTION,
                    t::text_primary(),
                )))
                .clicked()
                && let Some((_, checkpoint)) = self.retime_banner.take()
            {
                self.begin_restore(checkpoint, ui.ctx());
            }
        }
        if self.jobs.durable.is_some() || fraction.is_some() {
            row.spacing_mut().interact_size.y = t::STATUS_BAR_HEIGHT - t::SPACE_8;
            if row
                .add(
                    egui::Button::new(t::text("Cancel", t::CAPTION, t::text_primary()))
                        .min_size(egui::vec2(64.0, t::STATUS_BAR_HEIGHT - t::SPACE_8)),
                )
                .clicked()
            {
                self.cancel_job();
            }
        }
        let right = if self.discrepancy_open {
            "Audio unchanged · Draft"
        } else {
            "Local workspace"
        };
        row.label(t::text(right, t::CAPTION, t::text_subtle()));
        let left = Rect::from_min_max(
            rect.min,
            pos2(row.min_rect().left() - t::SPACE_20, rect.bottom()),
        );
        let color =
            if failure_message.is_some() || self.daw_notice.as_ref().is_some_and(Result::is_err) {
                t::status_failed()
            } else {
                t::text_muted()
            };
        view::line(
            ui,
            left,
            &status.replace('\n', " · "),
            t::font(t::CAPTION),
            color,
        );
        if let Some(fraction) = fraction {
            let bar = Rect::from_min_max(
                pos2(full.left(), full.bottom() - bar_h),
                full.right_bottom(),
            );
            ui.painter().rect_filled(bar, 0.0, t::bg_control());
            let mut filled = bar;
            filled.max.x = bar.left() + bar.width() * fraction;
            ui.painter().rect_filled(filled, 0.0, t::accent());
        }
    }
    fn poll_daw(&mut self) {
        for task in [
            &mut self.live_task,
            &mut self.logic_task,
            &mut self.final_cut_task,
        ] {
            while let Some(pending) = task.as_ref() {
                match pending.receiver.try_recv() {
                    Ok(DawEvent::Progress(message)) => self.daw_notice = Some(Ok(message)),
                    Ok(DawEvent::Finished(result)) => {
                        self.daw_notice = Some(result);
                        *task = None;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.daw_notice = Some(Err("DAW task stopped unexpectedly".into()));
                        *task = None;
                    }
                }
            }
        }
    }
    /// File name of the selected turn's first missing WAV, for the Missing
    /// audio card; `None` when nothing is missing.
    fn missing_file_name(&self, turn_idx: usize) -> Option<String> {
        let turn = self.episode.as_ref()?.turns.get(turn_idx)?;
        turn.wav_paths.iter().find(|p| !p.is_file()).map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        })
    }
    fn workspace_card(&mut self, ctx: &egui::Context) {
        let loading = self
            .pending
            .as_ref()
            .filter(|p| p.started.elapsed() >= LOAD_NOTICE_DELAY)
            .map(|p| p.path.clone());
        // Missing audio: only while the selected turn still lacks its WAV.
        let missing = if self.missing_audio_card {
            self.selected
                .filter(|i| {
                    self.episode
                        .as_ref()
                        .and_then(|e| e.turns.get(*i))
                        .is_some_and(|t| t.verification == V::MissingAudio)
                })
                .and_then(|i| {
                    let e = self.episode.as_ref()?;
                    Some((e.turns[i].index, self.missing_file_name(i)?))
                })
        } else {
            None
        };
        let device = self
            .device_error
            .as_ref()
            .filter(|_| !self.device_card_dismissed)
            .map(|message| {
                let position = self.transport.turn().map(|_| self.audio_position());
                (message.clone(), position)
            });
        if loading.is_none() && self.error.is_none() && missing.is_none() && device.is_none() {
            return;
        }
        let mut choose = false;
        let mut retry = None;
        let mut dismiss = false;
        let mut cancel = false;
        let mut chosen_device: Option<String> = None;
        egui::Window::new("Workspace state")
            .id(egui::Id::new("workspace_state"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .fixed_size(vec2(t::STATE_CARD_WIDTH, 0.0))
            .frame(
                egui::Frame::new()
                    .fill(t::bg_surface())
                    .stroke(egui::Stroke::new(t::BORDER, t::border_default()))
                    .corner_radius(t::RADIUS_CARD as u8)
                    .inner_margin(t::SPACE_16),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = t::SPACE_18;
                if let Some(path) = &loading {
                    let title = format!("Loading {}…", path.file_name().unwrap_or_default().to_string_lossy());
                    state_heading(ui, "loader-circle-22-accent", title);
                    ui.label(t::text(
                        "Reading turn metadata, audio paths and verification results.",
                        t::TEXT_13, t::text_muted(),
                    ));
                    let (bar, _) = ui.allocate_exact_size(
                        vec2(ui.available_width(), t::PROGRESS_HEIGHT), Sense::hover(),
                    );
                    ui.painter().rect_filled(bar, 0, t::bg_control());
                    let phase = (ui.input(|i| i.time) * 0.6).fract() as f32;
                    let width = bar.width() / 4.0;
                    let progress = Rect::from_min_size(
                        pos2(bar.left() + (bar.width() - width) * phase, bar.top()),
                        vec2(width, bar.height()),
                    );
                    ui.painter().rect_filled(progress, 0, t::accent());
                    cancel = t::secondary_button(ui, "Cancel", None, true).clicked();
                    ui.label(t::text(
                        "Your files remain local. Cancel keeps the current episode open.",
                        t::SECONDARY, t::text_muted(),
                    ));
                    ctx.request_repaint_after(Duration::from_millis(50));
                } else if let Some((path, error)) = &self.error {
                    state_heading(ui, "circle-alert-22-danger", "Couldn’t open this episode");
                    ui.label(t::text(
                        "Turn metadata could not be read. Choose a rendered episode directory \
                         or fix the metadata and try again.",
                        t::TEXT_13, t::text_muted(),
                    ));
                    ui.label(t::text(error, t::SECONDARY, t::status_failed()));
                    ui.horizontal(|ui| {
                        choose = t::primary_button(ui, "Choose directory", None, true).clicked();
                        if t::secondary_button(ui, "Try again", None, true).clicked() {
                            retry = Some(path.clone());
                        }
                        dismiss = t::secondary_button(ui, "Dismiss", None, true).clicked();
                    });
                    let hint = if self.episode.is_some() {
                        "The current episode is still open. A malformed directory does not erase it."
                    } else {
                        "Choose a directory containing episode_manifest.json."
                    };
                    ui.label(t::text(hint, t::SECONDARY, t::text_muted()));
                } else if let Some((message, position)) = &device {
                    state_heading(ui, "headphones-22-accent", "Audio output unavailable")
                        .on_hover_text(message);
                    let body = match position {
                        Some(position) => format!(
                            "The selected device was disconnected. Playback is paused at {}; \
                             your selection is unchanged. Choose another output to resume.",
                            view::time(position.as_millis() as u64)
                        ),
                        None => "The selected device was disconnected. Choose another output to continue.".to_owned(),
                    };
                    ui.label(t::text(body, t::TEXT_13, t::text_muted()));
                    ui.horizontal(|ui| {
                        let button = t::primary_button(ui, "Choose output", None, true);
                        egui::Popup::menu(&button).show(|ui| {
                            if self.device_list.is_empty() {
                                ui.label(t::text("No output devices found", t::SECONDARY, t::text_muted()));
                            }
                            for name in &self.device_list {
                                if ui.selectable_label(false, name).clicked() {
                                    chosen_device = Some(name.clone());
                                }
                            }
                        });
                        if button.clicked() { self.device_list = AudioOut::outputs(); }
                        dismiss = t::secondary_button(ui, "Dismiss", None, true).clicked();
                    });
                } else if let Some((index, file)) = &missing {
                    state_heading(ui, "volume-x-22-danger", format!("Audio missing · Turn {index:03}"));
                    ui.label(t::text(
                        format!("{file} was not found. Transcript and verification history are available. \
                                 Restore the file or regenerate the selected turn."),
                        t::TEXT_13, t::text_muted(),
                    ));
                    ui.horizontal(|ui| {
                        let preset = crate::runner::Preset::RegenerateTurns(self.selected_turns());
                        let spec = self.spec(&preset);
                        let reason = spec.as_ref().err().cloned().unwrap_or_default();
                        if t::primary_button(ui, "Regenerate selected", None, spec.is_ok())
                            .on_disabled_hover_text(reason).clicked()
                        {
                            self.request_job(preset, None, ctx);
                            dismiss = true;
                        }
                        dismiss |= t::secondary_button(ui, "Dismiss", None, true).clicked();
                    });
                }
            });
        if cancel {
            self.pending = None;
        }
        if dismiss {
            self.error = None;
            self.missing_audio_card = false;
            if device.is_some() {
                self.device_card_dismissed = true;
            }
        }
        if choose {
            self.pick(ctx);
        }
        if let Some(path) = retry {
            self.open(path, ctx);
        }
        if let Some(name) = chosen_device {
            self.choose_device(name);
        }
    }
}
impl Browser {
    fn show_fullscreen_picture(&mut self, ui: &mut Ui) {
        ui.painter()
            .rect_filled(ui.max_rect(), 0, egui::Color32::BLACK);
        let Some(turn) = self.selected else {
            return;
        };
        let position = self.audio_position();
        if let Some(frame) = self.picture_frame(turn, position) {
            let motion = if self.harness {
                None
            } else if let Some(path) = frame.clip.as_ref() {
                let rect = ui.max_rect();
                let (decode_w, decode_h) =
                    picture::Preview::P1080.decode_size(rect.width(), rect.height());
                self.motion
                    .present(ui.ctx(), path, frame.clip_ms, decode_w, decode_h)
            } else {
                self.motion.idle();
                None
            };
            if picture::show_fullscreen(
                ui,
                &frame,
                self.preferences.picture_youtube,
                &mut self.picture_tex,
                motion.as_ref(),
                self.picture_fullscreen_since
                    .is_some_and(|started| started.elapsed() < Duration::from_secs(4)),
            ) {
                self.set_picture_fullscreen(ui.ctx(), false);
            }
        } else {
            self.motion.idle();
        }
        if self.review_run.is_some() {
            self.show_review_hud(ui.ctx());
        }
    }

    fn show_review_hud(&mut self, ctx: &egui::Context) {
        let Some(run) = self.review_run.as_ref() else {
            return;
        };
        let current = run.current();
        let heading = if run.complete {
            "All changes verified".to_owned()
        } else {
            format!("Review {} of {}", run.pos + 1, run.queue.len())
        };
        let text = current.map_or_else(String::new, |turn| {
            self.editing.body(turn).map_or_else(
                || {
                    self.episode
                        .as_ref()
                        .and_then(|episode| episode.turns.get(turn))
                        .map(|turn| turn.first_words.clone())
                        .unwrap_or_default()
                },
                |body| script::display_body(body),
            )
        });
        let open_notes = current.map_or_else(Vec::new, |turn| {
            let Some(episode) = &self.episode else {
                return Vec::new();
            };
            self.notes.store.as_ref().map_or_else(Vec::new, |store| {
                store
                    .resolved(episode)
                    .into_iter()
                    .filter(|note| note.turn_idx == Some(turn) && note.note.is_open())
                    .map(|note| note.note.text)
                    .collect()
            })
        });
        let undo_available = self
            .review_undo
            .as_ref()
            .is_some_and(|undo| Instant::now() < undo.until);
        let mut verify = false;
        let mut leave = false;
        let mut undo = false;
        egui::Area::new(egui::Id::new("review_supercut_hud"))
            .anchor(egui::Align2::CENTER_BOTTOM, vec2(0.0, -28.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(t::bg_surface().gamma_multiply(0.96))
                    .stroke(egui::Stroke::new(t::BORDER, t::status_warning()))
                    .corner_radius(t::RADIUS_DIALOG as u8)
                    .inner_margin(egui::Margin::same(t::SPACE_14 as i8))
                    .show(ui, |ui| {
                        ui.set_width(560.0);
                        ui.heading(t::heading(heading, t::SECTION_TITLE));
                        if !text.is_empty() {
                            ui.label(t::text(text, t::BODY, t::text_primary()));
                        }
                        for note in open_notes {
                            ui.label(t::text(format!("⚑ {note}"), t::SECONDARY, t::note()));
                        }
                        ui.horizontal(|ui| {
                            if !run.complete {
                                verify = t::primary_button(ui, "✓ Verify and next", None, true)
                                    .clicked();
                            }
                            if undo_available {
                                undo = t::secondary_button(ui, "Undo verify", None, true).clicked();
                            }
                            leave =
                                t::secondary_button(ui, "Leave review  Esc", None, true).clicked();
                        });
                        ui.label(t::text(
                            "V/Enter verify · ←/→ move · Space pause · R replay · N note",
                            t::CAPTION,
                            t::text_muted(),
                        ));
                    });
            });
        if verify
            && let Some(turn) = current
            && self.verify_turn(turn)
        {
            let next = self.review_run.as_mut().and_then(|run| run.next());
            if let Some(next) = next {
                self.stop_audio();
                self.select(next);
                if let Some(run) = self.review_run.as_mut() {
                    run.begin_gap(Instant::now());
                }
            } else {
                self.stop_audio();
                if let Some(run) = self.review_run.as_mut() {
                    run.complete = true;
                }
            }
        }
        if leave {
            self.leave_review_run(ctx);
        }
        if undo {
            self.undo_review();
        }
    }

    /// AI sidebar (R7) on the left, the rest of the app beside it.
    fn show(&mut self, ui: &mut Ui) {
        if self.picture_fullscreen {
            self.show_main_fullscreen(ui);
            return;
        }
        self.ai.hidden = !self.preferences.show_ai;
        if ui.ctx().input_mut(|i| {
            i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::A,
            )
        }) && self.preferences.show_ai
        {
            self.ai.expanded = !self.ai.expanded;
        }
        let full = ui.max_rect();
        let (side, rest) = full.split_left_right_at_x(full.left() + self.ai.width());
        let episode = self.episode.as_ref().map(|episode| episode.dir.clone());
        self.ai.show(ui, side, episode);
        let mut main = ui.new_child(egui::UiBuilder::new().max_rect(rest));
        self.show_main(&mut main);
    }
    fn show_main(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(w) = self.waveforms.as_mut() {
            w.poll();
        }
        self.phase_k_poll(&ctx);
        self.phase_k_windows(&ctx);
        self.phase_m_windows(&ctx);
        self.shortcuts(&ctx);
        if self.project.data_open {
            self.project_data_screen(ui);
            self.settings_window(&ctx);
            self.pair_window(&ctx);
            self.phase_j_sheets(&ctx);
            return;
        }
        if self.mix.open {
            self.mix_screen(ui);
            self.settings_window(&ctx);
            self.pair_window(&ctx);
            self.phase_j_sheets(&ctx);
            return;
        }
        if self.project.picker || self.episode.is_none() {
            self.project_picker(ui);
            self.settings_window(&ctx);
            self.pair_window(&ctx);
            self.phase_j_sheets(&ctx);
            return;
        }
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, t::bg_window());
        let header = Rect::from_min_size(rect.min, vec2(rect.width(), t::HEADER_SLIM_HEIGHT));
        let progress_h = if self.render_progress().is_some() {
            t::PROGRESS_HEIGHT
        } else {
            0.0
        };
        let banner_h = if self.jobs.failure.is_some() || self.retime_banner.is_some() {
            t::FAILURE_BANNER_HEIGHT
        } else {
            0.0
        };
        let status = Rect::from_min_max(
            pos2(
                rect.left(),
                rect.bottom() - t::STATUS_BAR_HEIGHT - progress_h - banner_h,
            ),
            rect.max,
        );
        let playback = Rect::from_min_max(
            pos2(rect.left(), status.top() - t::PLAYBACK_BAR_HEIGHT),
            status.right_top(),
        );
        let strip_h = if self.discrepancy_open {
            t::AUDIO_STRIP_HEIGHT
        } else {
            0.0
        };
        let strip = Rect::from_min_max(
            pos2(rect.left(), playback.top() - strip_h),
            playback.right_top(),
        );
        let workspace = Rect::from_min_max(header.left_bottom(), strip.right_top());
        self.header(&mut view::region(ui, "header", header, t::bg_surface()));
        if self.discrepancy_open {
            self.discrepancy_audio_strip(&mut view::region(
                ui,
                "audio_strip",
                strip,
                t::bg_surface(),
            ));
        }
        self.playback(&mut view::region(ui, "playback", playback, t::bg_raised()));
        self.status(&mut view::region(ui, "status", status, t::bg_window()));
        if self.episode.is_some() && self.discrepancy_open {
            self.discrepancy_review(&mut view::region(
                ui,
                "discrepancy",
                view::inset(workspace, t::SPACE_16, t::SPACE_12),
                t::bg_window(),
            ));
        } else if self.episode.is_some() {
            let timeline = Rect::from_min_max(
                pos2(
                    workspace.left(),
                    workspace.bottom() - t::DOCK_TIMELINE_HEIGHT,
                ),
                workspace.max,
            );
            let review = Rect::from_min_max(workspace.min, timeline.right_top());
            // Stage stills column (R8) takes the right edge of the review
            // row when a plan loaded; `review` below is the remaining area.
            let stage_width = self
                .stage
                .as_ref()
                .map(|stage| stage.column_width())
                .or_else(|| self.stage_error.as_ref().map(|_| 180.0));
            let (review, stage_rect) = match stage_width {
                Some(width) if review.width() > width + 320.0 => {
                    let stage =
                        Rect::from_min_max(pos2(review.right() - width, review.top()), review.max);
                    (
                        Rect::from_min_max(review.min, pos2(stage.left(), review.bottom())),
                        Some(stage),
                    )
                }
                _ => (review, None),
            };
            let visible = self.visible_indices();
            let (matches, playing, selected_turn) = {
                let e = self.episode.as_ref().unwrap();
                let playing = self.transport.turn().and_then(|turn| {
                    let start = e.turns.get(turn)?.start_ms;
                    Some((turn, start + self.audio_position().as_millis() as u64))
                });
                (
                    self.find_visibility(),
                    playing,
                    self.selected.filter(|i| e.turns.get(*i).is_some()),
                )
            };
            let markers = self
                .editing
                .markers(self.episode.as_ref().unwrap().turns.len());
            let edited = markers.clone().unwrap_or_default();
            let note_markers = self.notes.store.as_ref().map_or_else(Vec::new, |store| {
                store
                    .resolved(self.episode.as_ref().unwrap())
                    .into_iter()
                    .map(|note| NoteMarker {
                        ms: note.ms,
                        speaker_idx: note
                            .turn_idx
                            .map(|idx| self.episode.as_ref().unwrap().turns[idx].speaker_idx),
                        open: note.note.is_open(),
                    })
                    .collect()
            });
            let render_progress = self.render_progress().cloned();
            let dock_action = timeline::show_dock(
                &mut view::region(ui, "timeline", timeline, t::bg_window()),
                self.episode.as_ref().unwrap(),
                &self.overview,
                &mut self.timeline,
                &matches,
                self.selected,
                playing,
                self.waveforms.as_ref(),
                &note_markers,
                &edited,
                render_progress.as_ref(),
                &mut self.editing,
            );
            if let Some((i, double)) = dock_action.clicked {
                if double {
                    self.open_editor(i);
                } else {
                    self.multi_select(i, ctx.input(|i| i.modifiers));
                }
            }
            if let Some(ms) = dock_action.seek_ms {
                self.seek_episode_time(ms);
            }
            let selected_turn = self.selected.or(selected_turn);
            let show_inspector = !self.preferences.inspector_hidden;
            let (right_rect, inspector_rect) = if show_inspector {
                let max = (review.width() - t::REVIEW_RIGHT_MIN).max(1.0);
                let width = self
                    .preferences
                    .inspector_width
                    .unwrap_or(review.width() * t::REVIEW_LEFT_FRACTION)
                    .clamp(t::REVIEW_LEFT_MIN.min(max), max);
                let left =
                    Rect::from_min_max(review.min, pos2(review.left() + width, review.bottom()));
                (Rect::from_min_max(left.right_top(), review.max), Some(left))
            } else {
                (review, None)
            };
            let tabs =
                Rect::from_min_size(right_rect.min, vec2(right_rect.width(), t::TAB_BAR_HEIGHT));
            let mut tabs_ui = view::region(
                ui,
                "review_tabs",
                view::inset(tabs, t::SPACE_12, 0.0),
                t::bg_window(),
            );
            let note_count = self.notes.store.as_ref().map_or(0, |store| {
                store.resolved(self.episode.as_ref().unwrap()).len()
            });
            let failed = self.episode.as_ref().unwrap().count(V::Failed);
            tabs_ui.horizontal(|ui| {
                for (label, choice) in [
                    ("Transcript".to_owned(), InspectorMode::SelectedTurn),
                    (format!("Notes {note_count}"), InspectorMode::Notes),
                    (format!("Verify {failed}"), InspectorMode::Verification),
                    ("Jobs".to_owned(), InspectorMode::Jobs),
                ] {
                    if ui
                        .selectable_label(
                            self.jobs.mode.unwrap_or(InspectorMode::SelectedTurn) == choice,
                            label,
                        )
                        .clicked()
                    {
                        self.jobs.mode = Some(choice);
                    }
                }
            });
            view::rule(ui, tabs);
            let mode = self.jobs.mode.unwrap_or(InspectorMode::SelectedTurn);
            let filter_h = if mode == InspectorMode::SelectedTurn {
                self.filter_height()
            } else {
                0.0
            };
            let filter =
                Rect::from_min_size(tabs.left_bottom(), vec2(right_rect.width(), filter_h));
            if filter_h > 0.0 {
                self.filter_bar(&mut view::region(ui, "filters", filter, t::bg_window()));
            }
            let table_rect = Rect::from_min_max(filter.left_bottom(), right_rect.max);
            let read_position = (self.preferences.read_along
                && matches!(self.transport, Transport::Playing(_)))
            .then(|| self.audio_position().as_millis() as u64);
            let note_counts = {
                let episode = self.episode.as_ref().unwrap();
                let mut counts = vec![0; episode.turns.len()];
                if let Some(store) = &self.notes.store {
                    for note in store.resolved(episode) {
                        if let Some(idx) = note.turn_idx
                            && let Some(slot) = counts.get_mut(idx)
                        {
                            *slot += 1;
                        }
                    }
                }
                counts
            };
            let review_flags = self.review_flags();
            let (clicked, edit_action, bubble_action) = if mode != InspectorMode::SelectedTurn {
                match mode {
                    InspectorMode::Jobs => self.jobs_panel(&mut view::region(
                        ui,
                        "jobs",
                        view::inset(table_rect, t::SPACE_12, 0.0),
                        t::bg_surface(),
                    )),
                    InspectorMode::Notes => {
                        let edited = self.editing.markers(self.episode.as_ref().unwrap().turns.len()).unwrap_or_default();
                        let controls = notes::AgentControls {
                            selected: &mut self.preferences.notes_agent,
                            installed: &self.notes_agents,
                            busy: self.jobs.busy() || self.editing.busy(),
                            edited_count: edited.len(),
                        };
                        let outcome = self.notes.show_panel(
                            &mut view::region(
                                ui,
                                "notes",
                                view::inset(table_rect, t::SPACE_16, t::SPACE_12),
                                t::bg_surface(),
                            ),
                            self.episode.as_ref().unwrap(),
                            controls,
                        );
                        if let Some(note) = outcome.jump {
                            self.jump_to_note(note);
                        }
                        if outcome.regenerate {
                            self.request_regenerate_edited(edited, &ctx);
                        }
                    }
                    InspectorMode::Verification => {
                        if let Some(turn) = self.selected {
                            self.verification_panel(
                                &mut view::region(
                                    ui,
                                    "verification",
                                    view::inset(table_rect, t::SPACE_16, 0.0),
                                    t::bg_surface(),
                                ),
                                turn,
                            );
                        }
                    }
                    InspectorMode::SelectedTurn => {}
                }
                (None, None, None)
            } else if self.editing.k.script_view {
                let action = phase_k::script_table(
                    &mut view::region(ui, "script_table", table_rect, t::bg_surface()),
                    &mut self.editing,
                    self.preferences.edit_mode,
                    !self.jobs.busy(),
                );
                (None, action, None)
            } else {
                table::show(
                    &mut view::region(ui, "table", table_rect, t::bg_surface()),
                    self.episode.as_ref().unwrap(),
                    &visible,
                    &mut self.table_cache,
                    self.selected,
                    self.transport.turn(),
                    read_position,
                    self.scroll_to.take(),
                    self.filters.failed_only,
                    &self.jobs.selected,
                    &edited,
                    &self.jobs.regenerated,
                    &review_flags,
                    &note_counts,
                    markers.is_none(),
                    &self.find,
                    &self.filters.search,
                    &self.preferences.find,
                    &mut self.editing,
                    self.preferences.edit_mode,
                    !self.jobs.busy() && self.pending.is_none(),
                    render_progress.as_ref(),
                    self.human_heard.as_mut().filter(|draft| !draft.in_card),
                )
            };
            self.edit_action(edit_action, &ctx);
            if let Some(action) = bubble_action {
                match action {
                    table::BubbleAction::Play(idx) => {
                        if self.transport.turn() == Some(idx) {
                            self.play_selected();
                        } else {
                            if self.select(idx) && self.transport != Transport::Playing(idx) {
                                let playable = self.episode.as_ref().is_some_and(|episode| {
                                    episode
                                        .turns
                                        .get(idx)
                                        .is_some_and(|turn| turn.verification != V::MissingAudio)
                                });
                                if playable {
                                    self.start_audio(idx);
                                } else {
                                    self.stop_audio();
                                    self.missing_audio_card = true;
                                }
                            }
                        }
                    }
                    table::BubbleAction::Regenerate(idx) => {
                        if self.select(idx) {
                            self.editing.k.action = Some(phase_k::MenuAction::Regenerate(idx));
                        }
                    }
                    table::BubbleAction::Note(idx) => {
                        if self.editing.allow_selection(idx, false) {
                            if self.transport.turn().is_some_and(|turn| turn != idx) {
                                self.stop_audio();
                            }
                            if self.select(idx) {
                                self.open_note_composer(&ctx);
                            }
                        }
                    }
                    table::BubbleAction::Edit(idx) => self.open_editor(idx),
                    table::BubbleAction::SoundsRight(idx) => self.record_human_verdict(
                        idx,
                        crate::human_verdicts::Verdict::SoundsRight,
                        None,
                    ),
                    table::BubbleAction::Heard(idx) => self.start_human_heard(idx, false, &ctx),
                    table::BubbleAction::HeardSave => self.save_human_heard(),
                    table::BubbleAction::HeardCancel => self.human_heard = None,
                    table::BubbleAction::UndoVerdict(idx) => {
                        self.record_human_verdict(idx, crate::human_verdicts::Verdict::Undo, None)
                    }
                    table::BubbleAction::Verify(idx) => {
                        self.verify_turn(idx);
                    }
                }
            }
            if let Some((i, double)) = clicked {
                if double {
                    self.open_editor(i);
                } else {
                    self.multi_select(i, ctx.input(|i| i.modifiers));
                }
            }
            let selected_turn = self.selected.or(selected_turn);
            if self.editing.k.script_view
                && let Some(rect) = inspector_rect
            {
                self.structure_panel(&mut view::region(
                    ui,
                    "structure_panel",
                    view::inset(rect, t::SPACE_12, 0.0),
                    t::bg_surface(),
                ));
            } else if let (Some(turn), Some(rect)) = (selected_turn, inspector_rect) {
                {
                    let (can_previous, can_next) = neighbour_targets(&visible, Some(turn));
                    let (can_previous, can_next) = (can_previous.is_some(), can_next.is_some());
                    let file_line = self
                        .selected_media
                        .as_ref()
                        .map(|(_, m)| m.file_line.clone())
                        .unwrap_or_default();
                    let position = self.audio_position();
                    let frame = self.picture_frame(turn, position);
                    let motion = if self.harness {
                        None
                    } else if let Some(path) = frame.as_ref().and_then(|frame| frame.clip.as_ref())
                    {
                        let clip_ms = frame.as_ref().map(|frame| frame.clip_ms).unwrap_or(0);
                        let (decode_w, decode_h) = self
                            .preferences
                            .picture_preview
                            .decode_size(rect.width(), rect.width() * 9.0 / 16.0);
                        self.motion.present(&ctx, path, clip_ms, decode_w, decode_h)
                    } else {
                        self.motion.idle();
                        None
                    };
                    let notice = match &self.picture {
                        picture::Source::Failed(error) => Some(error.clone()),
                        _ => None,
                    };
                    let mut youtube = self.preferences.picture_youtube;
                    let mut preview = self.preferences.picture_preview;
                    let mut picture_height = self.preferences.picture_height;
                    let edit_mode = self.preferences.edit_mode;
                    let read_along = self.preferences.read_along;
                    let auto_advance = self.preferences.auto_advance;
                    let note_summary =
                        self.notes.store.as_ref().map_or_else(String::new, |store| {
                            store
                                .resolved(self.episode.as_ref().unwrap())
                                .into_iter()
                                .filter(|note| note.turn_idx == Some(turn))
                                .map(|note| format!("{}  {}", view::time(note.ms), note.note.text))
                                .collect::<Vec<_>>()
                                .join("\n")
                        });
                    let (action, edit_action) = inspector::show(
                        &mut view::region(ui, "inspector", rect, t::bg_surface()),
                        InspectorMode::SelectedTurn,
                        self.episode.as_ref().unwrap(),
                        turn,
                        self.transport,
                        position,
                        auto_advance,
                        can_previous,
                        can_next,
                        &file_line,
                        &note_summary,
                        &mut self.editing,
                        edit_mode,
                        edited.contains(&turn),
                        self.jobs.regenerated.contains(&turn),
                        !self.jobs.busy() && self.pending.is_none(),
                        read_along,
                        frame.as_ref(),
                        notice.as_deref(),
                        &mut youtube,
                        &mut self.picture_tex,
                        motion.as_ref(),
                        &mut preview,
                        self.human_heard
                            .as_mut()
                            .filter(|draft| draft.in_card && draft.turn == turn),
                        &mut picture_height,
                    );
                    self.preferences.picture_youtube = youtube;
                    self.preferences.picture_preview = preview;
                    self.preferences.picture_height = picture_height;
                    self.edit_action(edit_action, &ctx);
                    match action {
                        Some(inspector::Action::Repair) => self.request_job(
                            crate::runner::Preset::Repair(Some(vec![
                                self.episode.as_ref().unwrap().turns[turn].index,
                            ])),
                            None,
                            &ctx,
                        ),
                        Some(inspector::Action::Verify) => {
                            self.request_job(crate::runner::Preset::Verify, None, &ctx)
                        }
                        Some(inspector::Action::Previous) => {
                            if let Some(t) = neighbour_targets(&visible, Some(turn)).0 {
                                self.select(t);
                            }
                        }
                        Some(inspector::Action::Next) => {
                            if let Some(t) = neighbour_targets(&visible, Some(turn)).1 {
                                self.select(t);
                            }
                        }
                        Some(inspector::Action::Review) => {
                            self.jobs.mode = Some(InspectorMode::Verification)
                        }
                        Some(inspector::Action::RunReadAlong) => {
                            self.request_job(crate::runner::Preset::ReadAlong, None, &ctx);
                        }
                        Some(inspector::Action::RunClipTranscripts) => {
                            self.request_job(crate::runner::Preset::ClipTranscripts, None, &ctx);
                        }
                        Some(inspector::Action::SoundsRight) => self.record_human_verdict(
                            turn,
                            crate::human_verdicts::Verdict::SoundsRight,
                            None,
                        ),
                        Some(inspector::Action::Heard) => {
                            self.start_human_heard(turn, true, &ctx)
                        }
                        Some(inspector::Action::HeardSave) => self.save_human_heard(),
                        Some(inspector::Action::HeardCancel) => self.human_heard = None,
                        Some(inspector::Action::UndoVerdict) => self.record_human_verdict(
                            turn,
                            crate::human_verdicts::Verdict::Undo,
                            None,
                        ),
                        Some(inspector::Action::Fullscreen) => {
                            self.set_picture_fullscreen(&ctx, true)
                        }
                        None => {}
                    }
                }
            }
            if let Some(inspector) = inspector_rect {
                let width = inspector.width();
                let max_w = (review.width() - t::REVIEW_RIGHT_MIN).max(1.0);
                let min_w = t::REVIEW_LEFT_MIN.min(max_w);
                let v_split = view::splitter_vertical(
                    ui,
                    "inspector_splitter",
                    inspector.right(),
                    review.top(),
                    review.bottom(),
                );
                if v_split.reset {
                    self.preferences.inspector_width = None;
                } else if v_split.drag_delta != 0.0 {
                    // Left review column grows when dragged to the right.
                    let next = (width + v_split.drag_delta)
                        .clamp(min_w, max_w)
                        .min(review.width());
                    self.preferences.inspector_width = Some(next);
                }
            }
            if let Some(stage_rect) = stage_rect {
                let mut stage_ui = view::region(
                    ui,
                    "stage_stills",
                    view::inset(stage_rect, t::SPACE_8, t::SPACE_8),
                    t::bg_surface(),
                );
                if let Some(error) = self.stage_error.clone() {
                    stage_ui.label(
                        t::text("Stage stills", t::BODY, t::text_primary()).font(t::bold(t::BODY)),
                    );
                    stage_ui.label(t::text(error, t::SECONDARY, t::status_failed()));
                } else {
                    let selected_turn_id = self.selected.and_then(|idx| {
                        self.episode
                            .as_ref()
                            .and_then(|e| e.turns.get(idx))
                            .map(|turn| turn.id.clone())
                    });
                    let action = match (&mut self.stage, &mut self.stage_client) {
                        (Some(stage), Some(client)) => crate::stage_view::show(
                            &mut stage_ui,
                            stage,
                            selected_turn_id.as_deref(),
                            Some(client as &mut dyn crate::router_client::RouterClient),
                        ),
                        (Some(stage), None) => crate::stage_view::show(
                            &mut stage_ui,
                            stage,
                            selected_turn_id.as_deref(),
                            None,
                        ),
                        _ => crate::stage_view::StageAction::None,
                    };
                    match action {
                        crate::stage_view::StageAction::OpenKitReview => {
                            self.audio_notice = Some(match crate::stage_view::open_kit_review() {
                                Ok(()) => "Opened Kit review".into(),
                                Err(error) => error,
                            });
                        }
                        crate::stage_view::StageAction::SelectTurn { turn_id, .. } => {
                            if let Some(position) = self
                                .episode
                                .as_ref()
                                .and_then(|e| e.turns.iter().position(|turn| turn.id == turn_id))
                                && self.selected != Some(position)
                            {
                                self.select(position);
                            }
                        }
                        crate::stage_view::StageAction::Submitted(context) => {
                            self.audio_notice = Some(format!(
                                "Sent {} stage frame(s) to the router",
                                context.frame_paths.len()
                            ));
                        }
                        crate::stage_view::StageAction::None => {}
                    }
                }
            }
        } else {
            self.empty(&mut view::region(ui, "empty", workspace, t::bg_window()));
        }
        self.workspace_card(&ctx);
        self.confirmation_dialog(&ctx);
        self.replace_dialog(&ctx);
        self.settings_window(&ctx);
        self.pair_window(&ctx);
        self.phase_j_sheets(&ctx);
        self.draft_guard(&ctx);
        let line = self.notes.turn_awaiting_line().and_then(|id| {
            let turns = &self.episode.as_ref()?.turns;
            let index = turns.iter().position(|turn| turn.id == id)?;
            self.editing.body(index).map(notes::excerpt)
        });
        if let Some(line) = line {
            self.notes.fill_line(line);
        }
        self.notes.show_composer(&ctx);
    }

    fn show_main_fullscreen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if let Some(waveforms) = self.waveforms.as_mut() {
            waveforms.poll();
        }
        self.shortcuts(&ctx);
        self.show_fullscreen_picture(ui);
        self.fullscreen_note_controls(&ctx);
        let line = self.notes.turn_awaiting_line().and_then(|id| {
            let turns = &self.episode.as_ref()?.turns;
            let index = turns.iter().position(|turn| turn.id == id)?;
            self.editing.body(index).map(notes::excerpt)
        });
        if let Some(line) = line {
            self.notes.fill_line(line);
        }
        self.notes.show_composer(&ctx);
    }

    /// Note and Dictate buttons over the full-screen picture. Holding N does the
    /// same as Dictate.
    fn fullscreen_note_controls(&mut self, ctx: &egui::Context) {
        if self.notes.composer_open() {
            return;
        }
        let (mut note, mut dictate) = (false, false);
        egui::Area::new(egui::Id::new("fullscreen_note_controls"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    note = t::secondary_button(ui, "Note  N", None, true).clicked();
                    dictate = t::secondary_button(ui, "● Dictate  hold N", None, true).clicked();
                });
            });
        if note || dictate {
            self.open_note_composer(ctx);
        }
        if dictate && self.notes.composer_open() {
            self.notes.start_dictation(ctx);
        }
    }
}
impl eframe::App for Browser {
    fn on_exit(&mut self) {
        dictate::shutdown();
    }
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_load(ctx);
        self.poll_live(ctx);
        self.remember_spot();
        self.poll_project(ctx);
        self.poll_jobs(ctx);
        self.poll_phase_j(ctx);
        self.poll_phase_m(ctx);
        self.poll_editing(ctx);
        self.poll_auto_retime(ctx);
        self.refresh_find();
        self.poll_review_save();
        self.poll_daw();
        self.poll_audio(ctx);
        if self.notes.poll() {
            ctx.request_repaint();
        }
        // A delayed repaint counts as pending, so a screenshot run would never settle.
        if self.episode.is_some() && self.capture.is_none() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        self.installer.poll(ctx);
        self.capture_logic(ctx);
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
        self.installer.show(ui.ctx());
        self.running_capture(ui.ctx());
        self.capture_settle(ui.ctx());
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.persist {
            if self.installer.dismissed {
                self.preferences.installer_dismissed_version =
                    Some(env!("CARGO_PKG_VERSION").into());
            }
            eframe::set_value(storage, STORAGE_KEY, &self.preferences);
        }
    }
    fn persist_egui_memory(&self) -> bool {
        self.persist
    }
}
/// Content height of the guidance column; mirrors `empty_left` item for item.
/// Item spacing is applied after each widget with the spacing in effect when
/// that widget was added, so the gap after the field label is still SPACE_20.
fn state_heading(ui: &mut Ui, icon: &str, title: impl Into<String>) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add(egui::Image::new(t::icon(icon)).fit_to_exact_size(egui::Vec2::splat(t::SPACE_22)));
        ui.label(t::heading(title, t::STATE_TITLE))
    })
    .inner
}
fn empty_left_height(ui: &Ui) -> f32 {
    let mut height = t::HERO_ICON;
    height +=
        t::SPACE_20 + t::wrapped_height(ui, HERO_TITLE_TEXT, t::bold(t::HERO_TITLE), t::EMPTY_LEFT);
    height +=
        t::SPACE_20 + t::wrapped_height(ui, HERO_BODY_TEXT, t::font(t::TEXT_14), t::EMPTY_LEFT);
    height += t::SPACE_20 + t::BUTTON_HEIGHT;
    height += t::SPACE_20 + t::SPACE_16 + t::line_height(ui, t::bold(t::FIELD_LABEL));
    let lines = DIR_LIST.len() as f32;
    height +=
        t::SPACE_20 + t::line_height(ui, t::mono(t::BODY)) * lines + t::SPACE_7 * (lines - 1.0);
    height
}
/// Left column of the empty workspace. Returns true when Open Episode was clicked.
fn empty_left(ui: &mut Ui, new: &mut bool) -> bool {
    let mut open = false;
    ui.spacing_mut().item_spacing.y = t::SPACE_20;
    ui.add(
        egui::Image::new(t::icon("folder-open-42-accent"))
            .fit_to_exact_size(egui::Vec2::splat(t::HERO_ICON)),
    );
    ui.label(t::heading(HERO_TITLE_TEXT, t::HERO_TITLE));
    ui.label(t::text(HERO_BODY_TEXT, t::TEXT_14, t::text_muted()));
    ui.horizontal(|ui| {
        open |=
            t::primary_button(ui, "Open Episode", Some("folder-open-16-on-accent"), true).clicked();
        *new |= t::secondary_button(ui, "New Episode…", None, true).clicked();
        ui.label(t::text("Cmd+O", t::BODY, t::text_muted()));
    });
    ui.add_space(t::SPACE_16);
    t::field_label(ui, DIR_LIST_TITLE);
    ui.spacing_mut().item_spacing.y = t::SPACE_7;
    for text in DIR_LIST {
        ui.label(
            egui::RichText::new(text)
                .font(t::mono(t::BODY))
                .color(t::text_muted()),
        );
    }
    open
}
/// Inspector FILE field content and probed total duration for one turn: WAV
/// names plus channel layout and sample rate decoded from the first readable
/// segment. Missing or undecodable files are named, never invented.
fn probe_turn(wavs: &[PathBuf]) -> SelectedMedia {
    let names: Vec<String> = wavs
        .iter()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        })
        .collect();
    if names.is_empty() {
        return SelectedMedia {
            file_line: "no audio segments".into(),
            duration: None,
        };
    }
    let mut duration = Some(Duration::ZERO);
    let mut info = None;
    let mut missing = false;
    for path in wavs {
        match audio::probe(path) {
            Some(probed) => {
                info = info.or(Some(probed));
                duration = duration.and_then(|total| probed.duration.map(|d| total + d));
            }
            None => {
                missing = true;
                duration = None;
            }
        }
    }
    let suffix = if missing {
        "file missing".to_string()
    } else if let Some(info) = info {
        info.to_string()
    } else {
        "unreadable".to_string()
    };
    SelectedMedia {
        file_line: format!("{} · {suffix}", names.join(" + ")),
        duration,
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn opened_when(timestamp: u64) -> String {
    match now().saturating_sub(timestamp) / 86400 {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        days => format!("{days} days ago"),
    }
}
/// ISO 8601 timestamp → the design's `18 Sep 2026, 10:26` in local time.
/// Unparseable values pass through unchanged.
fn rendered_when(iso: &str) -> std::borrow::Cow<'_, str> {
    use chrono::{Datelike, Timelike};
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    match chrono::DateTime::parse_from_rfc3339(iso) {
        Ok(dt) => {
            // Snapshot tests call `use_fixed_clock` so the same PNG is produced
            // in every timezone. Interactive runs keep the local clock.
            let fixed = FIXED_CLOCK.load(std::sync::atomic::Ordering::Relaxed);
            let (day, month, year, hour, minute) = if fixed {
                let utc = dt.with_timezone(&chrono::Utc);
                (utc.day(), utc.month(), utc.year(), utc.hour(), utc.minute())
            } else {
                let local = dt.with_timezone(&chrono::Local);
                (
                    local.day(),
                    local.month(),
                    local.year(),
                    local.hour(),
                    local.minute(),
                )
            };
            format!(
                "{} {} {}, {:02}:{:02}",
                day,
                MONTHS[(month - 1) as usize],
                year,
                hour,
                minute
            )
            .into()
        }
        Err(_) => iso.into(),
    }
}
static FIXED_CLOCK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Format rendered dates in UTC. Snapshot tests call this before the first frame.
pub fn use_fixed_clock() {
    FIXED_CLOCK.store(true, std::sync::atomic::Ordering::Relaxed);
}

const LONG_EDITOR_BODY: &str = "\
We can control electrons so precisely that this sentence wraps across the transcript \
column. The inline editor keeps the tag toolbar on the same row block and stays at \
least three text lines tall, including pause, beat, emphasis, tone, and clip.";

fn install_fixture_script(app: &mut Browser, long: bool) {
    let bodies = [
        if long {
            LONG_EDITOR_BODY
        } else {
            "Hello, world."
        },
        "Two chunks in order.",
        "Not checked yet.",
    ];
    let turns = bodies
        .into_iter()
        .enumerate()
        .map(|(index, body)| crate::script::ScriptTurn {
            index,
            turn_id: format!("turn-{}", index + 1),
            speaker_id: if index == 1 { "bob" } else { "alice" }.into(),
            display_name: if index == 1 { "Bob" } else { "Alice" }.into(),
            header_line: index * 3,
            body_start: index * 3 + 1,
            body_end: index * 3 + 2,
            body: body.into(),
        })
        .collect();
    app.editing.turns = Some(crate::script::ScriptTurns {
        script_path: PathBuf::from("script.md"),
        script_sha256: "fixture".into(),
        line_ending: "\n".into(),
        turns,
    });
    app.editing.changes = Some(crate::script::Changes {
        inserted: Vec::new(),
        modified: Vec::new(),
        deleted: Vec::new(),
        unchanged: 3,
    });
    app.editing.loaded_sha256 = Some("fixture".into());
    app.editing.load_requested = false;
    if let Some(episode) = &app.episode {
        app.editing.registry.speakers = episode
            .speakers
            .iter()
            .map(|speaker| crate::structure::Speaker {
                id: speaker.id.clone(),
                name: speaker.name.clone(),
                engine: speaker.engine.clone(),
                has_expressive: false,
            })
            .collect();
    }
}

/// ffmpeg's missing-file line embeds a fresh pointer. Snapshots keep the text.
fn stable_tool_text(error: &str) -> String {
    let mut rest = error;
    let mut out = String::new();
    while let Some(index) = rest.find("0x") {
        out.push_str(&rest[..index]);
        out.push_str("0x0");
        let digits = rest[index + 2..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .count();
        rest = &rest[index + 2 + digits..];
    }
    out.push_str(rest);
    out
}

fn install_project_fixture(app: &mut Browser) {
    let report =
        crate::project::Report::parse(include_bytes!("../tests/fixtures/phase_l/show.json"))
            .unwrap_or_else(|message| panic!("{message}"));
    app.project.root = Some(report.root.clone());
    app.project.snapshot = Some(crate::project::Snapshot {
        report: report.clone(),
        hashes: Default::default(),
    });
    app.project.draft = Some(report);
    app.project.pending = None;
}

/// Finder and the Dock start the bundle with only the system directories on
/// PATH. ffmpeg, ffprobe, and uv live in Homebrew, and without them the picture
/// stays empty with no error.
fn extend_path() {
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<std::path::PathBuf> = std::env::split_paths(&current).collect();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let extra = std::path::PathBuf::from(extra);
        if extra.is_dir() && !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    if let Ok(joined) = std::env::join_paths(dirs) {
        // SAFETY: runs first in `run`, before any thread is spawned.
        unsafe { std::env::set_var("PATH", joined) };
    }
}

pub fn run() -> eframe::Result {
    extend_path();
    if std::env::args().nth(1).as_deref() == Some("--transcribe-wav") {
        let Some(path) = std::env::args_os().nth(2) else {
            eprintln!("scriptcast-ui: --transcribe-wav requires PATH");
            std::process::exit(2);
        };
        match dictate::transcribe_file(std::path::Path::new(&path)) {
            Ok(text) if !text.trim().is_empty() => println!("{}", text.trim()),
            Ok(_) => {
                eprintln!("scriptcast-ui: no speech was recognised");
                std::process::exit(1);
            }
            Err(error) => {
                eprintln!("scriptcast-ui: {error}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if std::env::args().nth(1).as_deref() == Some("--job-worker") {
        let path = std::env::args_os().nth(2).expect("worker record");
        if let Err(message) = crate::detached::worker(std::path::Path::new(&path)) {
            eprintln!("{message}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let cli = match capture::Cli::parse(std::env::args_os().skip(1)) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("scriptcast-ui: {message}\n\n{}", capture::USAGE);
            std::process::exit(2);
        }
    };
    if cli.help {
        println!("{}", capture::USAGE);
        std::process::exit(0);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("scriptCast — Episode workspace")
            .with_inner_size(cli.size)
            .with_min_inner_size(t::WINDOW_MIN)
            .with_decorations(true),
        persist_window: cli.persist(),
        ..Default::default()
    };
    let capturing = cli.screenshot.is_some();
    let result = eframe::run_native(
        "scriptcast-ui",
        options,
        Box::new(move |cc| Ok(Box::new(Browser::new(cc, &cli)))),
    );
    if capturing {
        // A finished capture exits the process itself; reaching this point
        // means the window closed before the screenshot arrived.
        eprintln!("scriptcast-ui: window closed before the screenshot was captured");
        std::process::exit(1);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_folder_preferences_round_trip_and_old_preferences_still_load() {
        let old: Preferences = serde_json::from_str("{}").unwrap();
        assert!(old.cli_dir.is_none());
        assert!(old.read_along);
        assert_eq!(old.picture_preview, picture::Preview::P1080);
        assert!(old.timeline_height.is_none());
        assert!(old.inspector_width.is_none());
        assert!(!old.inspector_hidden);
        assert_eq!(old.appearance, t::Appearance::default());
        let preferences = Preferences {
            cli_dir: Some(PathBuf::from("/tmp/scriptcast-b2/my cli folder")),
            read_along: false,
            timeline_height: Some(420.0),
            inspector_width: Some(480.0),
            inspector_hidden: true,
            appearance: t::Appearance {
                accent: [1, 2, 3],
                text_scale: 1.1,
                ..t::Appearance::default()
            },
            ..Preferences::default()
        };
        let saved = serde_json::to_string(&preferences).unwrap();
        let restored: Preferences = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.cli_dir, preferences.cli_dir);
        assert!(!restored.read_along);
        assert_eq!(restored.timeline_height, Some(420.0));
        assert_eq!(restored.inspector_width, Some(480.0));
        assert!(restored.inspector_hidden);
        assert_eq!(restored.appearance, preferences.appearance);
    }

    #[test]
    fn discrepancy_mode_toggle_persists() {
        let old: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!(
            old.discrepancy_mode,
            crate::discrepancy::ReviewMode::WhisperOnly
        );
        let preferences = Preferences {
            discrepancy_mode: crate::discrepancy::ReviewMode::Ensemble,
            ..Preferences::default()
        };
        let restored: Preferences =
            serde_json::from_str(&serde_json::to_string(&preferences).unwrap()).unwrap();
        assert_eq!(
            restored.discrepancy_mode,
            crate::discrepancy::ReviewMode::Ensemble
        );
    }

    #[test]
    fn inspector_hidden_persists_and_defaults_false() {
        let old: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!old.inspector_hidden);
        let preferences = Preferences {
            inspector_hidden: true,
            ..Preferences::default()
        };
        let restored: Preferences =
            serde_json::from_str(&serde_json::to_string(&preferences).unwrap()).unwrap();
        assert!(restored.inspector_hidden);
    }

    #[test]
    fn daw_progress_completion_and_worker_loss_update_status() {
        let mut app = Browser::default();
        let (sender, receiver) = mpsc::channel();
        app.logic_task = Some(DawTask { receiver });
        sender
            .send(DawEvent::Progress("Writing episode.fcpxml…".into()))
            .unwrap();
        app.poll_daw();
        assert!(app.logic_task.is_some());
        assert_eq!(app.daw_notice, Some(Ok("Writing episode.fcpxml…".into())));
        sender
            .send(DawEvent::Finished(Err("export failed".into())))
            .unwrap();
        app.poll_daw();
        assert!(app.logic_task.is_none());
        assert_eq!(app.daw_notice, Some(Err("export failed".into())));

        let (sender, receiver) = mpsc::channel();
        app.logic_task = Some(DawTask { receiver });
        drop(sender);
        app.poll_daw();
        assert!(app.logic_task.is_none());
        assert_eq!(
            app.daw_notice,
            Some(Err("DAW task stopped unexpectedly".into()))
        );
    }

    fn fixture() -> Episode {
        Episode::load(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/episode_small"),
        )
        .unwrap()
    }
    #[test]
    fn filters_intersect_and_never_manufacture_verification() {
        let e = fixture();
        let mut f = Filters::default();
        assert_eq!(f.matches(&e), [true, true, true]);
        f.search = "WORLD".into();
        assert_eq!(f.matches(&e), [true, false, false]);
        f.search.clear();
        f.failed_only = true;
        assert_eq!(f.matches(&e), [false, true, false]);
        f.speaker = Some(0);
        assert_eq!(f.matches(&e), [false, false, false]);
    }
    #[test]
    fn failed_open_keeps_episode_and_recent_history() {
        let ctx = egui::Context::default();
        let mut app = Browser::default();
        app.accept_episode(fixture(), &ctx);
        app.select(1);
        let (sender, receiver) = mpsc::channel();
        sender
            .send(Err(LoadError {
                path: "bad/episode_manifest.json".into(),
                cause: "invalid JSON".into(),
            }))
            .unwrap();
        app.pending = Some(PendingLoad {
            path: "bad".into(),
            started: Instant::now(),
            receiver,
            canceled: Arc::new(AtomicBool::new(false)),
        });
        app.poll_load(&ctx);
        assert_eq!(app.episode.as_ref().unwrap().turns.len(), 3);
        assert_eq!(app.selected, Some(1));
        assert_eq!(app.preferences.recent.len(), 1);
        assert!(app.error.is_some());
    }
    #[test]
    fn canceled_result_cannot_replace_current_episode() {
        let ctx = egui::Context::default();
        let mut app = Browser::default();
        app.accept_episode(fixture(), &ctx);
        let (sender, receiver) = mpsc::channel();
        app.pending = Some(PendingLoad {
            path: "canceled".into(),
            started: Instant::now(),
            receiver,
            canceled: Arc::new(AtomicBool::new(false)),
        });
        app.pending = None;
        assert!(sender.send(Ok(fixture())).is_err());
        app.poll_load(&ctx);
        assert_eq!(app.preferences.recent.len(), 1);
    }

    #[test]
    fn workspace_states_layout_headlessly_without_panics() {
        let ctx = egui::Context::default();
        t::apply(&ctx);
        let mut app = Browser::default();
        for size in [t::WINDOW_SIZE, t::WINDOW_MIN] {
            for state in 0..6 {
                app.pending = None;
                app.error = None;
                app.transport = Transport::Idle;
                app.missing_audio_card = false;
                app.device_error = None;
                if state == 0 {
                    app.episode = None;
                } else {
                    app.accept_episode(fixture(), &ctx);
                }
                let mut sender = None;
                if state == 2 {
                    let (tx, receiver) = mpsc::channel();
                    sender = Some(tx);
                    app.pending = Some(PendingLoad {
                        path: "fixture".into(),
                        started: Instant::now() - LOAD_NOTICE_DELAY,
                        receiver,
                        canceled: Arc::new(AtomicBool::new(false)),
                    });
                }
                if state == 3 {
                    app.error = Some((
                        "bad".into(),
                        "episode_manifest.json: invalid JSON at line 1".into(),
                    ));
                }
                if state == 4 {
                    // Missing audio card for the selected turn: point a WAV at
                    // a nonexistent path so the card's real-file lookup runs.
                    app.select(1);
                    let turn = &mut app.episode.as_mut().unwrap().turns[1];
                    turn.wav_paths[0] = PathBuf::from("/nonexistent/turn_2_0.wav");
                    turn.verification = V::MissingAudio;
                    app.missing_audio_card = true;
                }
                if state == 5 {
                    // Unavailable device card with a paused transport.
                    app.select(0);
                    app.transport = Transport::Paused(0);
                    app.device_error = Some("simulated loss".into());
                    app.device_list = vec!["Test Speaker".into()];
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size.into())),
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                assert!(!output.shapes.is_empty());
                output.textures_delta.clear();
                drop(sender);
            }
        }
    }
    #[test]
    fn space_and_esc_drive_the_transport_state_machine() {
        use SpaceAction as A;
        let all_playable = |_| true;
        // No selection: Space does nothing.
        assert_eq!(
            space_action(Transport::Idle, None, all_playable),
            (Transport::Idle, A::Nothing)
        );
        // Idle + selection: play it.
        assert_eq!(
            space_action(Transport::Idle, Some(4), all_playable),
            (Transport::Playing(4), A::Play(4))
        );
        // Playing the selected turn: pause; paused: resume.
        assert_eq!(
            space_action(Transport::Playing(4), Some(4), all_playable),
            (Transport::Paused(4), A::Pause)
        );
        assert_eq!(
            space_action(Transport::Paused(4), Some(4), all_playable),
            (Transport::Playing(4), A::Resume)
        );
        // A different selection switches immediately, from playing or paused.
        assert_eq!(
            space_action(Transport::Playing(4), Some(7), all_playable),
            (Transport::Playing(7), A::Play(7))
        );
        assert_eq!(
            space_action(Transport::Paused(4), Some(7), all_playable),
            (Transport::Playing(7), A::Play(7))
        );
        // A missing-audio turn never starts; the caller shows the card.
        let missing_two = |i: usize| i != 2;
        assert_eq!(
            space_action(Transport::Idle, Some(2), missing_two),
            (Transport::Idle, A::Missing(2))
        );
        assert_eq!(
            space_action(Transport::Playing(1), Some(2), missing_two),
            (Transport::Idle, A::Missing(2))
        );
        // Esc stops anything playing and is a no-op when idle.
        assert_eq!(
            esc_action(Transport::Playing(4)),
            (Transport::Idle, EscAction::Stop)
        );
        assert_eq!(
            esc_action(Transport::Paused(4)),
            (Transport::Idle, EscAction::Stop)
        );
        assert_eq!(
            esc_action(Transport::Idle),
            (Transport::Idle, EscAction::Nothing)
        );
    }
    #[test]
    fn note_playhead_uses_audio_position_or_selected_turn_start() {
        let episode = fixture();
        let turn = &episode.turns[0];
        assert_eq!(
            note_playhead(&episode, Transport::Idle, Some(0), Duration::from_secs(9)),
            Some((0, 0, turn.start_ms))
        );
        let duration = turn.end_ms - turn.start_ms;
        assert_eq!(
            note_playhead(
                &episode,
                Transport::Paused(0),
                Some(2),
                Duration::from_millis(duration + 500),
            ),
            Some((0, duration, turn.end_ms))
        );
        assert_eq!(
            note_playhead(&episode, Transport::Idle, None, Duration::ZERO),
            None
        );
    }

    #[test]
    fn plain_n_is_ignored_while_typing_or_a_dialog_is_open() {
        assert!(note_shortcut_allowed(false, false));
        assert!(!note_shortcut_allowed(true, false));
        assert!(!note_shortcut_allowed(false, true));
    }
    #[test]
    fn auto_advance_targets_next_visible_turn_and_stops_at_the_end() {
        let mut e = fixture();
        // Speaker filter leaves turns 1 and 3 (indices 0 and 2) visible:
        // the next visible turn under the filter after 0 is 2, not 1.
        let filters = Filters {
            speaker: Some(0),
            ..Filters::default()
        };
        let visible: Vec<usize> = filters
            .matches(&e)
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.then_some(i))
            .collect();
        assert_eq!(visible, [0, 2]);
        assert_eq!(advance_target(&e, &visible, 0), Some(2));
        assert_eq!(
            advance_target(&e, &visible, 2),
            None,
            "end of the list stops"
        );
        assert_eq!(
            advance_target(&e, &visible, 1),
            None,
            "a turn filtered out mid-play has no advance target"
        );
        // A missing-audio turn cannot play and is skipped over.
        e.turns[1].verification = V::MissingAudio;
        let all: Vec<usize> = (0..e.turns.len()).collect();
        assert_eq!(advance_target(&e, &all, 0), Some(2));
        // All remaining turns missing: stop.
        e.turns[2].verification = V::MissingAudio;
        assert_eq!(advance_target(&e, &all, 0), None);
    }
    #[test]
    fn inspector_labels_transcript_only_with_real_expected_text() {
        let e = fixture();
        // Turn 1 has a passed stress.json entry: TRANSCRIPT with its text.
        assert_eq!(
            inspector::transcript_field(&e.turns[0]),
            ("Transcript", "Hello, world.")
        );
        // Turn 2's failed entry also carries expected text.
        assert_eq!(
            inspector::transcript_field(&e.turns[1]),
            ("Transcript", "Two chunks in order.")
        );
        // Turn 3 has no entry: FIRST WORDS from TURN_INDEX.csv, never
        // labelled a transcript.
        assert_eq!(
            inspector::transcript_field(&e.turns[2]),
            ("First words", "Not checked yet.")
        );
        // An entry with empty expected text falls back to first words too.
        let mut hollow = e.turns[0].clone();
        hollow.verify.as_mut().unwrap().expected = "  ".into();
        assert_eq!(
            inspector::transcript_field(&hollow),
            ("First words", "Hello, world.")
        );
    }
    #[test]
    fn reopening_an_episode_returns_to_the_saved_spot() {
        let ctx = egui::Context::default();
        let mut app = Browser::default();
        app.accept_episode(fixture(), &ctx);
        app.select(2);
        app.remember_spot();
        let saved = serde_json::to_string(&app.preferences).unwrap();
        let mut fresh = Browser::default();
        fresh.preferences = serde_json::from_str(&saved).unwrap();
        fresh.accept_episode(fixture(), &ctx);
        assert_eq!(fresh.selected, Some(2));
        let old: Preferences = serde_json::from_str("{}").unwrap();
        assert!(old.spots.is_empty(), "old preferences carry no spots");
    }

    #[test]
    fn held_n_repeats_and_typed_n_are_dropped_but_other_keys_stay() {
        let key = |key, repeat| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: egui::Modifiers::NONE,
        };
        let mut events = vec![
            key(egui::Key::N, true),
            egui::Event::Text("n".into()),
            egui::Event::Text("N".into()),
            key(egui::Key::A, true),
            egui::Event::Text("a".into()),
        ];
        drop_held_n(&mut events);
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn ai_sidebar_is_off_unless_settings_turns_it_on() {
        assert!(!Preferences::default().show_ai);
        let saved: Preferences = serde_json::from_str("{}").expect("old preferences load");
        assert!(!saved.show_ai);
        let ctx = egui::Context::default();
        t::apply(&ctx);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, t::WINDOW_SIZE.into())),
            ..Default::default()
        };
        let mut app = Browser::default();
        app.ai.expanded = true;
        ctx.run_ui(input(), |ui| app.show(ui)).textures_delta.clear();
        assert_eq!(app.ai.width(), 0.0, "hidden rail takes no width");
        app.preferences.show_ai = true;
        ctx.run_ui(input(), |ui| app.show(ui)).textures_delta.clear();
        assert!(app.ai.width() > 0.0);
    }

    #[test]
    fn live_results_update_without_touching_playback_or_selection() {
        let ctx = egui::Context::default();
        let mut app = Browser::default();
        app.accept_episode(fixture(), &ctx);
        app.select(1);
        app.transport = Transport::Playing(1);
        let mut fresh = fixture();
        fresh.turns[1].verification = V::Passed;
        assert!(app.apply_live_results(fresh));
        assert_eq!(app.episode.as_ref().unwrap().turns[1].verification, V::Passed);
        assert_eq!(app.selected, Some(1));
        assert!(matches!(app.transport, Transport::Playing(1)));
        let mut shorter = fixture();
        shorter.turns.pop();
        assert!(!app.apply_live_results(shorter));
    }

    #[test]
    fn inspector_renders_headlessly_in_all_transport_states() {
        let ctx = egui::Context::default();
        t::apply(&ctx);
        for transport in [Transport::Idle, Transport::Playing(0), Transport::Paused(0)] {
            let mut app = Browser::default();
            app.accept_episode(fixture(), &ctx);
            app.select(0);
            app.transport = transport;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, t::WINDOW_SIZE.into())),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            assert!(!output.shapes.is_empty());
            output.textures_delta.clear();
        }
    }
    #[test]
    fn rendered_when_formats_local_time_and_passes_garbage_through() {
        let formatted = rendered_when("2026-09-18T12:00:00.000000Z");
        assert!(
            formatted.contains("Sep 2026, "),
            "unexpected format: {formatted}"
        );
        assert!(!formatted.contains('T') && !formatted.ends_with('Z'));
        assert!(formatted.contains(':'), "no clock time in {formatted}");
        assert_eq!(rendered_when("not a timestamp"), "not a timestamp");
        assert_eq!(rendered_when(""), "");
    }
    #[test]
    fn empty_columns_fit_the_default_window_without_scrolling() {
        let ctx = egui::Context::default();
        t::apply(&ctx);
        let app = Browser::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let workspace = t::WINDOW_SIZE[1]
                - t::EPISODE_HEADER_HEIGHT
                - t::PLAYBACK_BAR_HEIGHT
                - t::STATUS_BAR_HEIGHT;
            let available = workspace - t::SPACE_20 * 2.0;
            assert!(empty_left_height(ui) <= available);
            assert!(app.empty_right_height(ui) <= available);
        });
        output.textures_delta.clear();
    }
}
