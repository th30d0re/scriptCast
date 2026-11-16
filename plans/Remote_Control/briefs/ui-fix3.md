# UI fix round 3

Same PROHIBITIONS as `ui-fix1.md` (no git, no simctl, finish builds before reporting; logs `apple/ScriptCastRemote/logs/ui-fix3-build.log`, `remote/logs/ui-fix3-cargo.log`). This round you may also edit `AppModel.swift`, `Protocol/Messages.swift` (additive optional fields only), and `remote/src/` + `remote/tests/` for item 3. Build `remote/` with `--offline`.

Operator feedback after round 2:

## 1. Remove the Projects tab
It is a placeholder that does nothing ("Manage projects on your Mac"). Delete `ProjectsView.swift` (and its pbxproj entries) and the `Tab("Projects", …)`. Compact `TabView` keeps Episodes and Settings only.

## 2. No hidden `•••` menu: show the actions as separate buttons
The operator does not want actions hidden behind an ellipsis, on the Duo cover bar or on iPad. Replace `EpisodeActionsMenu` (and the `Menu("More actions", …)` in `ContentView.swift:276`) with individual toolbar buttons, each icon-only with a VoiceOver label:
- Choose episode (`list.bullet`) — only where the episode list is not already visible
- Pair device (`qrcode`)
- Reload episode (`arrow.clockwise`) — disabled with no episode
- Jobs (`hammer`) — disabled with no episode
On the Duo cover screen put them as separate `ToolbarItem`s in `.primaryAction` / `.topBarTrailing` (wrapped in a `ToolbarItemGroup`) so the system shows them as separate buttons in its vertical bar. Do not use `Menu`. On iPad put them as separate glass buttons inside the header capsule, after the Mac name. Afterwards `grep -rn 'Menu(' apple/ScriptCastRemote/Sources` must be empty except for the speaker filter picker.

## 3. Detect stale audio (text on screen ≠ words in the audio)
Cause, found on the host: `scripts/iphone-duo.md` was rewritten after the render, so the turn text served by `get_turn_text` (read from the current script) no longer matches the rendered WAVs listed in `episode_manifest.json`. The app must say so instead of silently highlighting the wrong words.
- Server: find how `turn_id` in `episode_manifest.json` is derived (search the Python render code read-only, e.g. `grep -rn turn_id` in the repo's Python package; do not edit Python). If it is a hash of the turn text, recompute it for the current script turn and compare. If not derivable, compare the script file's mtime/sha to the manifest's `created_at` and mark every turn stale when the script is newer. Add an optional `audio_stale: bool` to the turn (or turn-text) response and an `audio_stale_turns: int` to the episode summary. Add a test in `remote/tests/` with a fixture whose script changed after render.
- App: when `audio_stale` is true, show a small warning label on the turn ("Audio is from an older script") in the row, the reading view, and the expanded player, and turn off the word highlight for that turn (show plain text, no moving word). The episode card shows `N turns out of date` when `audio_stale_turns > 0`. Offer the existing re-render path (`plan_job` `precision-insert`) from the reading view's warning.

## Acceptance
- App `** BUILD SUCCEEDED **`, tests compile; `cargo test --offline --manifest-path remote/Cargo.toml` green including the new test.
- No `Projects` string in the app sources; the `Menu(` grep as above.
- Report item → change, and how `turn_id` is derived (file:line).

## Notes for the fallback worker (Cursor)
- Codex already found the derivation: `turn_id = sha256(payload)[:16]` from `_compute_turn_id(speaker_id, clean_text, occurrence)` in the Python render code (see `grep -rn _compute_turn_id` under this repo). Port that exact function to Rust (same payload string format, same `clean_text` normalisation) and compare it with the manifest's `turn_id` per turn. Port it exactly; add a test that pins one known (speaker, text, occurrence) → id pair taken from the Python source.
- The vendored `.cargo-home` in this checkout lacks crates; build `remote/` with the default `CARGO_HOME` and without `--offline`.
- None of items 1–3 have been started; the code is as round 2 left it.
