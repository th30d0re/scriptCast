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

## Round B (2026-12-11)

- Kept the existing virtualised chat-bubble implementation. Shot/note chips and the note action now use painted symbols; the action strip straddles the bubble edge with reserved clearance, fixed-size controls, and a contrasting play button. Added a geometry regression test and preserved selection-refusal guards for bubble actions.
- Moved picture and selected-turn details to the left, with a persisted splitter; the picture reserves space for the card and stays above the scrollable details. The card includes timing/state, Regenerate, Repair, Verify, Edit, and Source/Shot/Verify/Note rows. Existing panel editing, ensemble, file information and read-along prompts remain below. Duplicate inspector transport controls were removed.
- Transcript / Notes / Verify / Jobs tabs control the right panel. Script view, discrepancy review, stage stills and the hidden-inspector preference remain wired. Filters are in the transcript column: speaker counts, failed count, edited-turn regeneration, and Find. Overflowing filter chips scroll horizontally; Find/Replace expands into wrapped controls. Cmd-F and Cmd-Option-F return to Transcript before focusing the field.
- Header is one slim line. Less-frequent commands remain in Episode; Live/Logic/Pair move there at narrow widths. Picture format/resolution controls wrap when needed.
- No invented source/shot/note data: absent values show an em dash. Verify uses the existing episode-wide job (its tooltip states that scope); Repair targets the selected turn. The mockup's picture “Pop out” control was not added because no existing action backs it.
- CPU-only interaction coverage checks 1100×1080 and 1728×1080 layouts, tab navigation, Cmd-F from Jobs, and unobstructed inline-editor Save/Cancel controls. No app or fermion launch was performed; final visual comparison is left to the orchestrator. The sandbox has no WGPU adapter, so all 13 snapshot tests stop before rendering, rather than reaching the 12 known image comparisons. Snapshot baselines were not changed.
- Build/test logs: `ui/target/round-b-build.log`, `ui/target/round-b-test.log`; focused layout log: `ui/target/round-b-layout.log`. Final results are recorded below.
- Formatting was limited to touched files with child-module traversal disabled. The requested edition-2021 formatter rejected existing let chains; the crate declares edition 2024, which was used instead. `pair.rs` retains its original 21-insertion/7-deletion formatting diff. No commit was made.
- Final verification: offline release build passed (14 dead-code warnings, including retained legacy layout helpers). Full offline test run: **297 passed, 7 ignored, 13 failed**; every failure is the snapshot target's **No adapter found** error. Both new CPU layout/interaction tests and the action-strip geometry regression pass. `git diff --check` passes.

## Human verdicts, resizable picture, and full screen (2026-12-14)

- Done: exact-audio human verdicts (`Sounds right`, editable `I heard…`, Undo), append-only project `human_verdicts.jsonl`, injectable training-audio copy root, reload/redo hash matching, user status labels, failed-count/filter updates, G/H shortcuts, and audio-row context-menu access. The existing reviewer-decision block remains unchanged; no automatic word-pair suppression was added.
- Done: a persisted horizontal picture splitter with double-click reset, width-following default geometry, 16:9 landscape and 9:16 reel fitting, and native macOS full screen from the control, F, or picture double-click. Esc/F/double-click exit; playback and turn-navigation shortcuts remain active; full-screen motion requests a 1080p decode.
- Tests added: verdict round trip/reload, audio-hash invalidation, Undo, equality normalization, malformed-line warning, human-heard persistence, failed count, picture bounds/growth, and full-screen on/off. Full offline result: **306 passed, 7 ignored, 13 failed**; all 13 failures are the expected snapshot-target `No adapter found` error. Snapshot baselines were not changed.
- Choice: an Undo line is a tombstone for the latest matching `(turn_id, segment hashes)` decision and restores the current checker result. Duplicate segment hashes share one training WAV, named by content hash.
- Not done: no automatic suppression, accepted-word-pair learning, or snapshot re-recording; visual snapshot rendering remains unavailable without a WGPU adapter.
- Review fixes (orchestrator): audio is hashed only for turns with a saved verdict (not all takes on every load); a verdict lapses when the script text changes; the "I heard…" field opens in one place and takes focus once (the bubble and card fields fought for focus); Escape cancels it; the default picture height keeps the card's buttons visible. Baselines re-recorded.
- Not tested in a live window: clicking the new buttons, typing in the field, dragging the splitter, full screen.
