# SPEC — UI fix round 4 (ScriptCastRemote)

Implement `plans/Remote_Control/briefs/ui-fix4.md` exactly. Work in `/Users/emmanuel/Dev/Tools/scriptCast`.

## PROHIBITIONS
- Do NOT run `git` in any form.
- Do NOT boot simulators or run `simctl`.
- Edit only: `apple/ScriptCastRemote/Sources/ContentView.swift`, `Sources/Views/*`, `Sources/Audio/TurnPlayer.swift` (only if needed for waveform URL/cache helpers), and `project.pbxproj` when adding `TurnWaveform.swift`.
- Do not touch `Net/` (except reading `audioURL`), `Protocol/`, `AppModel.swift` (except a read-only computed property if truly needed), `remote/`, `ui/`, `plans/` (except this SPEC is already here), or Python.
- No new package dependencies. Keep OpenDyslexic 3. Keep `UIBackgroundModes` = audio only. No ATS keys.
- Log build to `apple/ScriptCastRemote/logs/ui-fix4-build.log`. Finish the build before reporting.
- Write findings to `plans/Remote_Control/briefs/ui-fix4-FINDINGS.md` before the final report.

## Screenshots (already annotated by operator)
`/Users/emmanuel/.claude/uploads/ebf2d86d-10fa-4763-9f3a-370e1997c88f/` — `992eaa58`, `857495b4`, `2da5e850`, `06dfeb8a`, `d5566a8c` `-image.png`.

## Established facts (file:line)

### Item 1 — actions in system toolbar, not header capsule
- Folded cover already uses `EpisodeActionsToolbar` as `ToolbarItemGroup(placement: .primaryAction)` in `EpisodeActionsMenu.swift:8-35` and `EpisodeList.swift:81-96` / `TurnTable.swift:67-74`. Shot 2 shows that rail is correct.
- Unfolded/regular iPad path draws the same actions inside `AppHeaderBar.headerCapsule` via `EpisodeHeaderActions` — `ContentView.swift:245-269` and `EpisodeActionsMenu.swift:38-67`. Shots 3 and 5 circle those icons in the capsule.
- **Change:** Remove `EpisodeHeaderActions` from the capsule. Capsule keeps only `ConnectionStatusPill` + Mac name (or drop capsule if Connected+name fit as toolbar leading). Put Choose episode / Pair / Reload / Jobs / Settings as separate `ToolbarItem`s (reuse/extend `EpisodeActionsToolbar`) on every regular-width layout that currently relies on the capsule. On Duo the system vertical bar picks them up; on iPad they sit as trailing nav-bar items. No app-drawn button rows that duplicate a system bar.
- Add Settings to `EpisodeActionsToolbar` when not already provided by system tabs (`usesSystemTabs` is false).

### Item 2 — episode title as inline navigation title
- `TurnTable.swift:58` sets `.navigationTitle(episode.title)` but column layouts use nested `NavigationStack`s under `AppHeaderBar`, so the title becomes a large clipped heading (`iphone-d…` / `phone-duo-ov` in shots 1, 3, 5).
- `hingedLayout` hardcodes `.navigationTitle("scriptCast Remote")` at `ContentView.swift:165` — wrong; use episode title when available.
- **Change:** Episode title = `.navigationTitle` + `.navigationBarTitleDisplayMode(.inline)` on the chrome that owns the toolbar (outer NavigationStack for hinged; for flat regular, put title on a single chrome NavigationStack or the header row — do not leave a separate large title under the header). Remove stray clipped left-edge letters (sidebar/header label rendered off-screen).

### Item 3 — turn filter bar wrap
- `TurnTable.swift:98-150`: HStack with optional `Episodes` button, `speakerPicker`, `Spacer`, `turnSearch` capped at width 160. Speaker text wraps letter-by-letter (shots 1, 3, 5).
- **Change:**
  - Remove the `Episodes` button from this bar (`browseEpisodes` stays a toolbar action only).
  - Speaker picker: single-line capsule — `.lineLimit(1)`, `.fixedSize()`, keep `.pickerStyle(.menu)`.
  - Search fills remaining width; when available width < ~280 pt, collapse to icon button that expands into a field (local `@State` is fine).
  - Use `GeometryReader` or `ViewThatFits` / width preference to implement the 280 pt threshold.

### Item 4 — detail reading font
- `SelectedTurn` in `TurnTable.swift:377-380` uses `fixedSize: horizontalSizeClass == .compact ? 24 : 34` (~40-ish with dynamic type on regular). Operator wants ~22 pt when pane width < 500, ~26 pt otherwise. Line spacing 6 (set on `ReadingView` or at call site — `ReadingView.swift:16` currently uses `Design.Spacing.small` = 8).
- **Change:** Pass font size from pane `geometry.size.width` in `SelectedTurn` (already has `GeometryReader`). Use 22 if width < 500 else 26. Set `.lineSpacing(6)` for detail-pane reading. Expanded player keeps its larger sizes (`ExpandedPlayer.swift:8-9, 49-51`).

### Item 5 — mini player transport → Duo system bar; full width
- `MiniPlayer.swift:93-96, 140-171` keeps play/pause and ±15 in the mini player row.
- **Change:** On Duo (folded and unfolded): detect via `Environment(\.postureContext)` — treat as Duo when `hingeFrame != nil` OR `posture == .folded` OR `usesSystemTabs` (folded cover TabView). Put play/pause and skip-forward-15 as toolbar items in the system's vertical bar (`ToolbarItemGroup` with `.bottomBar` preferred; if that fails to compile/place, try `.statusBar` / `.primaryAction` and document which placement you used in FINDINGS). Mini player then shows only grabber, title/text, waveform — shorter. On iPad (no hinge, not folded tabs): transport stays in the mini player.
- Toolbar items must live on a `NavigationStack` that is visible — attach to the same stacks that already host `EpisodeActionsToolbar` (ContentView hinged, EpisodeList/TurnTable when showsToolbar, and/or a dedicated toolbar host wrapping the mini-player inset). Prefer one clear place so icons appear once.
- Mini player must span to the right edge of the content (shot 5): remove or reduce trailing inset that leaves a gap; horizontal padding should not leave a dead strip before the system rail. Keep safe padding from content, but the glass surface should reach the content's trailing edge.

### Item 6 — real waveform scrubber; landscape transport right
- `ExpandedPlayer.swift:147-165` has `Slider(` — remove it. Yellow annotation: waveform + slider are redundant.
- `MirroredWaveform` at `ExpandedPlayer.swift:235-256` uses `sin(...)` fake heights — delete. `WaveformBars.swift:38-41` also uses `sin` fake heights — replace with real peaks.
- **Add** `Sources/Views/TurnWaveform.swift`:
  1. Resolve turn audio URL the same way the player does: `RemoteClient.audioURL(episodeID:turnIndex:)` via existing `urlProvider` / AppModel path. Prefer reading through whatever MiniPlayer/TurnPlayer already use (`AppModel` already calls `client.audioURL` around line 372). If you need a URL from the view layer, add a small read-only helper on AppModel or use the client through model — do not invent a second auth scheme.
  2. Download once via `URLSession` to a cache file (Caches directory, keyed by turn id).
  3. Read with `AVAudioFile`, reduce to N peak values (N ≈ width/4 pt, one bar per 4 pt) = max absolute sample per bucket.
  4. Cache peaks in memory keyed by turn id.
  5. Flat placeholder until ready.
- Waveform scrubber UI: drag or tap to seek; played portion accent, remainder dimmed; elapsed / remaining under it. Use `player.seek(to:)`. Respect `player.canSeek`.
- Share the same peaks with mini player's `WaveformBars` (pass peaks array or observe a shared `TurnWaveformStore`).
- Landscape (`width > height`): transport row (previous, −15, play, +15, next) on the right beside the waveform. Portrait: transport centred under the waveform.
- Add `TurnWaveform.swift` to `project.pbxproj` (PBXFileReference + PBXBuildFile + group + Sources build phase). Mirror existing file UUID style.

## Acceptance (you run these)
```bash
mkdir -p apple/ScriptCastRemote/logs
xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj \
  -scheme ScriptCastRemote \
  -destination 'generic/platform=iOS Simulator' \
  build 2>&1 | tee apple/ScriptCastRemote/logs/ui-fix4-build.log
# must contain ** BUILD SUCCEEDED **

grep -rn 'Slider(' apple/ScriptCastRemote/Sources/Views/ExpandedPlayer.swift   # empty
grep -n 'random\|seed\|sin(' apple/ScriptCastRemote/Sources/Views/WaveformBars.swift \
  apple/ScriptCastRemote/Sources/Views/ExpandedPlayer.swift
# no sin/random/seed used for bar heights (SpectrogramBackdrop may keep sin — do not touch unless required)
```
Existing tests (`ProtocolFixtureTests`, `WordHighlightingTests`, `PostureLayoutTests`) must still compile (build covers them if in the same target; if a test target exists, build that scheme too or `xcodebuild test` is NOT required — compile is enough; do not run simctl).

## Report format (write into FINDINGS.md)
For each item 1–6: change made (files + brief description). For toolbar placements that may not land in the Duo vertical bar, state which placement you used. List anything you could not place where asked.

## Stop conditions
- If audio WAV cannot be downloaded without editing Net/AppModel beyond a read-only helper, stop item 6 download wiring, report the blocker, and still remove Slider + fake sin bars with a placeholder peaks API.
- Negative outcome is acceptable if documented.
