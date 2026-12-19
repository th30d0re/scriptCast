# UI fix round 1 — make the app match the Figma frames

## PROHIBITIONS (read first)
- Do NOT run `git` in any form.
- Edit only files under `apple/ScriptCastRemote/Sources/Views/`, `apple/ScriptCastRemote/Sources/ContentView.swift`, and `project.pbxproj` if you add a file. Do not touch `Net/`, `Protocol/`, `AppModel.swift` (except adding a read-only computed property if truly needed), `remote/`, `ui/`, `plans/`, or Python.
- No new package dependencies. Keep OpenDyslexic 3 as the app font (`Font.scriptCast`). Keep `UIBackgroundModes` = audio only. No ATS keys.
- Do not boot simulators or run `simctl`. The orchestrator checks the screens.
- Build output goes to `apple/ScriptCastRemote/logs/ui-fix1-build.log`. Finish the build before you report.

## Inputs
- Audit: `plans/Remote_Control/ui-redesign/audit-1.md` (items D1–D8, P1–P5). Fix every item marked high or medium.
- Reference PNGs (open and look at them): `plans/Remote_Control/figma/iphone-duo/189-1971_folded-portrait-light.png`, `iphone-duo/191-5769_folded-expanded-player.png`, `iphone-duo/191-6132_unfolded-expanded-player.png`, `ipad/189-1955_ipad-landscape-light.png`, `ipad/189-1961_ipad-portrait-light.png`, `ipad-mini/205-5746_ipad-mini-portrait-light.png`.

## Required changes
1. **Mini player (D1, D2, P5)** in `MiniPlayer.swift`: one compact row. Left: `Speaker · Turn 004` (one line, accent, caption), the turn text (one line, truncated), then a full-width `WaveformBars` (height ~18) under both. Right: a 44 pt filled accent circle play/pause (white glyph) and a skip-forward 15 button; on regular width also skip-back 15. Grabber stays on top. Total height about 96 pt on phone, 100 pt on iPad. On iPad it spans the full window width along the bottom. Content above it must end above it: apply it with `safeAreaInset(edge: .bottom)` on the outermost content of every layout (list, detail, split view) so scroll views get the inset, not as an overlay.
2. **Detail on compact width (D3, D4)** in `TurnTable.swift` `SelectedTurn` and `ReadingView.swift`: a surface card (radius 20) with a back-style header `‹ Turns / 004` and `of 96` on the right, speaker chip + duration, reading text at `.title2` size (about 24 pt; regular width uses about 34 pt), the current word in accent colour with an underline (no box), spoken words ink, upcoming secondary, then an "Edit text" glass button that opens the existing edit sheet. Remove the "Selected turn" nav title on compact width.
3. **Turn rows (D5)**: rows must show their text preview on first paint. Trigger `model.loadTurnTextIfNeeded` from each row's `.task(id:)` (it already exists) and show a two-line placeholder (redacted) instead of a spinner while loading.
4. **Expanded player (D6, D7, D8)** in `ExpandedPlayer.swift` and `SpectrogramBackdrop.swift`:
   - Remove the nav title; keep only the grabber at the top and the swipe-down dismiss (keep an accessibility escape action and a VoiceOver-visible collapse button).
   - Order top to bottom: previous turn (dimmed, 2 lines), current turn (speaker chip + index, bold text 32 pt compact / 40 pt regular, current word light accent), next 2 turns dimmed, then pinned at the bottom: mirrored waveform, scrubber with elapsed / remaining, transport row = previous, skip back 15, 64 pt white circle play/pause with accent glyph, skip forward 15, next. No glass card behind the transport.
   - The lyrics scroll so the current turn stays in view (`ScrollViewReader`, scroll to current on change).
   - Backdrop: draw a visible grid of spectrogram cells (columns ≈ 6 pt wide, rows ≈ 6 pt) with the existing rules (draw above 0.12, opacity 0.18 + 0.7·v, peak colour above 0.85), deep navy base, then blur 18 and the 38% black overlay. The cells must still be recognisable as cells after the blur — tune cell size, not the blur.
5. **iPad chrome (P1, P2, P3)** in `ContentView.swift` / `EpisodeList.swift` / `TurnTable.swift`:
   - Regular width: no `TabView`. Header: title + `login · Signed in with Tailscale` (not the endpoint URL) on the left; on the right one glass capsule containing the Connected pill, the Mac name, and a `•••` menu (Pair device, Projects, Settings, Jobs). The compact cover screen keeps its system `TabView`.
   - Three columns as rounded surface cards on the canvas with 16 pt gaps: Episodes 260 pt, Turns 400 pt, Detail fills. Exactly one `•••` on screen (the header one); remove the per-column "More actions".
   - Episode cards: title, `N turns · mm:ss` on one line, edited line; no wrapping at 260 pt.
   - Detail pane per the iPad PNG: header, chip + duration, reading text, Up next, Edit text, Audio source, Jobs card at the bottom.
   - iPad mini portrait: Episodes column collapses to the sidebar toggle; Turns 300 pt; Detail fills.

## Acceptance (the orchestrator re-runs; your report is not evidence)
- `xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj -scheme ScriptCastRemote -destination 'generic/platform=iOS Simulator' build` → `** BUILD SUCCEEDED **`, and the existing tests (`ProtocolFixtureTests`, `WordHighlightingTests`, `PostureLayoutTests`) still compile.
- `grep -rn "TabView" Sources` shows it used only for compact width.
- `grep -rn "More actions" Sources/Views` → at most one definition used on regular width.
- Report: files changed, how each audit item was addressed (item id → change), anything skipped and why.
