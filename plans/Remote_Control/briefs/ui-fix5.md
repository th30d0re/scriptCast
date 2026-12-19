# UI fix round 5 (continues round 4, same chat)

Same rules as round 4: iPhone Duo only for UI, iPad and iPad mini unchanged; no git; no simctl; finish builds (log `apple/ScriptCastRemote/logs/ui-fix5-build.log`). This round you may also edit `remote/src/` and `remote/tests/` for item 4 (build without `--offline`).

Host review of round 4 on the Duo simulator: transport in the bar and the real waveform work. Fix:

1. **Settings shows twice on the cover screen.** There is a Settings button in the toolbar group AND the Settings tab. Remove the toolbar Settings button wherever the Settings tab is visible.
2. **`DeviceKind.isDuo` is unreliable.** It is a static, non-observable flag that only turns true after `PostureLayout` happens to see a hinge, so the first render (and the folded cover, which may report no division) can take the iPad branch, and views never re-render when it flips. Replace it with `UIDevice.current.userInterfaceIdiom == .phone` (this app only targets iPad and iPhone Duo; compact iPhone is gated as Phase F), keep the DEBUG override, and delete `markHingeCapable`.
3. **Real waveform leaked to iPad.** `WaveformBars` now uses measured peaks everywhere, including the iPad mini player. Keep measured peaks on the Duo only; on iPad restore exactly the round-3 behaviour (the round-3 version of `WaveformBars` is at `/tmp/claude-501/round3-src/Sources/Views/WaveformBars.swift`). Then diff every iPad code path against `/tmp/claude-501/round3-src/Sources/` and report anything else that changes iPad behaviour.
4. **Turn text vanishes while the Mac renders.** `remote/src/edit.rs` `get_turn_text` takes `episode_lock::try_lock` (exclusive) just to read, so during any render it returns Busy and the app shows "No text available for this turn." and "Turn audio". Reads must not need the exclusive lock: read the script without it (a torn read is harmless here since `script_sha256` is returned and edits re-check it). Keep the lock for `edit_turn`. Add a test in `remote/tests/` that holds the episode lock and still gets turn text. In the app, if a text request fails with busy anyway, show "Mac is rendering. Text will load when it's done." and retry every 5 s, instead of "No text available".

Acceptance: app `** BUILD SUCCEEDED **`, tests compile, `cargo test --manifest-path remote/Cargo.toml` green, report item → change.
