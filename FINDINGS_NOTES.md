# Playhead notes findings

## Files changed

- `ui/src/notes.rs` — lossless, atomic `notes.json` store; position resolution; queue and composer UI; store tests.
- `ui/src/app_main.rs` — playhead capture, Note/Notes controls, shortcuts, queue navigation, polling, and UI integration.
- `ui/src/audio.rs` — load audio directly into a paused state for silent note jumps.
- `ui/src/inspector.rs` — fourth `Notes` inspector mode.
- `ui/src/find_replace.rs` — Notes entry in the existing View side-panel menu.
- `ui/src/timeline.rs` — bright open-note and dim done-note markers in the overview and speaker lanes.
- `ui/src/capture.rs` — `--inspector notes` and `--note-composer` parsing, help, validation, and tests.
- `CARGO_BUILD_NOTES.log` — captured tail-readable output from the final offline release build.
- `FINDINGS_NOTES.md` — this handoff.

`ui/src/pair.rs` was not edited.

## Verification

- `cargo build --release --offline --manifest-path ui/Cargo.toml`: passed cleanly with no warnings. The final incremental verification finished in 0.51s; output is in `CARGO_BUILD_NOTES.log` (the preceding full optimized link finished in 2m 15s).
- Unit/integration tests before the GPU snapshot target: 286 passed, 0 failed, 7 ignored.
- The final `snapshots` test binary could not create a WGPU render adapter in this sandbox. Its 13 tests failed before rendering with `CustomNativeAdapterSelectionError("No adapter found")`: `ai_sidebar`, `audition`, `clips`, `context_menu`, `episode_browser_idle`, `failed_job_banner`, `inline_row_editor`, `inline_row_editor_actions_take_clicks`, `new_episode_sheet`, `pipeline_stopped`, `selected_turn`, `stage_scroll`, and `voices`.
- Focused notes-store run: 5 passed, 0 failed. Store coverage includes missing file; add/edit/status/delete; external-edit merge; unknown-field preservation; corrupt/unknown-version protection; and current/fallback position resolution.
- Additional unit coverage verifies playhead computation, plain-N suppression while typing/dialogs are active, and both capture flags.

## Limits and decisions

- I did not launch the app or attempt screenshots because the sandbox has no usable graphics adapter, as expected.
- A note uses up to the first 14 words of the current editor body when available, otherwise the manifest/TURN_INDEX first-words text.
- When a stored `turn_id` is gone, the queue marks the row `line changed` and maps stored episode time to the current turn containing that time. If no turn contains it, the note remains visible but cannot be jumped to.
- External `notes.json` changes are checked once per second while an episode is open. Every mutation independently re-reads the file immediately before applying its one id-scoped change.

# Redesign round A findings (2026-12-10)

Built by Codex (stopped at a quota limit), finished and checked by the orchestrator.

## What is in it

- One bottom dock replaces the top timeline: overview strip, ruler, filled waveform in speaker colour, numbered turn blocks, transport row.
- Note popup restyled; on-device Phonon-2 dictation (`ui/src/dictate.rs`).
- OLED theme (default) and Graphite, chosen in Settings > Appearance.
- `ui/scripts/bundle-mac.sh` builds an app bundle with the microphone usage string. It does not install.

## Fixed after the Codex run

- Transcript area had zero width (blank window).
- Two missing transport icons panicked at draw time.
- Screenshot runs never settled (scroll animation).
- Turn blocks were squashed; idle playhead missing; time readout cut off; popup quote empty while the script loaded.
- Dock had lost search dimming, pinch zoom, scrolling, hover details.
- Engine lookup ran on the UI thread; closing during model load orphaned `fermion serve`.

## Verification

- Release build passes. Tests: 294 passed, 12 failed. All 12 are image comparisons in `tests/snapshots`; baselines are not updated.
- `--transcribe-wav` on turn 144 of YT02v2_ov returned the line ("two-group" heard as "to group").
- Microphone capture has NOT been tested.

## Left open

- No per-speaker "Lanes" view; speakers are told apart by colour.
- Dead code from the old timeline (8 warnings): `timeline::show`, `zoom_button`, `bars_cached`, `wave_strip`, `splitter_horizontal`.
- `ui/src/pair.rs` carries a rustfmt-only change from the Codex run. Leave it out of the commit.
- `CARGO_BUILD_NOTES.log` is a scratch file. Leave it out of the commit.
