# scriptCast Remote — UI redesign (Liquid Glass, iPad / iPad mini / iPhone Duo)

Implements the Figma design exported in `plans/Remote_Control/figma/` (file `8mO8UiLLEMNEutFSkjalPD`, page App) in the existing SwiftUI app `apple/ScriptCastRemote/`. Server and protocol do not change.

## Worker choice

**Codex `gpt-5.6-sol`, effort medium**, one session per stage, resumed for fix rounds (same model that shipped Phases B–E of this app without regressions). Claude reviews, builds on the host, drives the simulator with argent, and commits. Reasons not to use the others here:
- Kimi: weaker on Swift 6 strict concurrency and newer SwiftUI APIs (`onHingeChange`, glass effects).
- Gemini via agy: good for research, not trusted for multi-file Swift edits in this repo.

Stage U4 (hinge postures) uses effort **high** because the API is new and the layouts branch three ways.

## Rules for every stage (copy into each brief)

- Do NOT run `git`. Do not edit `plans/`, `remote/`, `ui/`, or Python.
- Files owned are listed per stage; touch nothing else. New files go in `apple/ScriptCastRemote/Sources/Views/` and must be added to `project.pbxproj`.
- Swift 6, iOS 27 SDK, no new package dependencies, no ATS keys, `UIBackgroundModes` stays `audio` only.
- Every colour, radius, and spacing goes through `Design.swift` tokens (they mirror the Figma variable collection "scriptCast Remote · Appearance": canvas, surface, ink, secondary, line, accent, tint, glass; Light and Dark).
- Use system Liquid Glass (`glassEffect`, `GlassEffectContainer`, `.buttonStyle(.glass)`), `TabView`, and `.toolbar` so the system places bars. Do not draw fake status bars, camera cut-outs, or tab capsules.
- Build: `xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj -scheme ScriptCastRemote -destination 'generic/platform=iOS Simulator' build > apple/ScriptCastRemote/logs/<stage>.log 2>&1`, then the existing `ProtocolFixtureTests`. Finish both before reporting; paste the `** BUILD **` and test result lines.
- Do not boot simulators. Claude runs them.
- Report: files changed, each acceptance item with evidence, anything you could not do.

## Stages

| Stage | Scope | Figma reference | Owned files | Effort |
|---|---|---|---|---|
| U1 | Tokens + mini player | `components/189-1995`, all iPad frames | `Design.swift`, `TurnTable.swift` (`PlayerBar`, `TurnRow`), new `MiniPlayer.swift`, new `WaveformBars.swift` | medium |
| U2 | Reading view with word highlight | `ipad/189-1955`, `ipad/189-1961` | `TurnTable.swift` (`SelectedTurn`), new `ReadingView.swift`, `TurnPlayer.swift` (publish playback time only) | medium |
| U3 | Expanded player | `iphone-duo/191-5769`, `191-6132` | new `ExpandedPlayer.swift`, new `SpectrogramBackdrop.swift`, `ContentView.swift` | medium |
| U4 | Duo postures + iPad mini | `iphone-duo/190-*`, `191-5173`, `191-5366`, `191-5378`, `193-*`; `ipad-mini/*` | `ContentView.swift`, new `PostureLayout.swift`, new `TentCastView.swift` | high |
| U5 | Cover screen + navigation chrome | `iphone-duo/189-1971`, `190-5227`, `191-5366` | `ContentView.swift`, `EpisodeList.swift`, `SettingsView.swift` | medium |
| U6 | Visual verification | all | none (Claude only) | — |

U1 → U2 → U3 run in order (U2 and U3 depend on the mini player and the playback-time publisher). U4 and U5 both own `ContentView.swift`, so they run one after the other, not in parallel.

---

### U1 — Tokens and mini player

1. In `Design.swift`, make sure the eight Figma colour tokens exist as asset or dynamic colours in Light and Dark, plus radii (card 20, capsule full) and spacing (8/12/16/20/24). Replace hard-coded values in owned files.
2. New `MiniPlayer`: a glass capsule pinned to the bottom (`safeAreaInset(edge: .bottom)`), holding speaker + turn title, play/pause, next, and a live `WaveformBars` (about 40 bars driven by the current turn's `AVPlayer` progress; static bars when paused). A grabber at the top.
3. Remove the duplicate pause/skip controls from `TurnRow` (the inline play buttons are gone in Figma) and from `SelectedTurn`'s transport. The mini player is the only transport.
4. Tapping a row selects and plays that turn (as it does now).

Acceptance: build and tests green; `grep -n "skip(seconds" Sources/Views` shows a call only in `MiniPlayer`/`ExpandedPlayer`; no colour literal (`Color(red:`, `#`) in owned files.

### U2 — Reading view with word highlight

The server gives no word timings (`Turn` has `startMS`/`endMS` only). Highlight by proportional interpolation: split the turn text into words, weight each by character count plus 1, and map `currentTime / duration` onto the cumulative weights. Keep this in a pure function `wordIndex(at:progress:words:)` with a unit test in the test target (new file, add to the pbxproj).

1. `TurnPlayer` publishes `currentTime` (a `@Published` or `@Observable` property updated by a periodic time observer at 10 Hz). No other change to `TurnPlayer`.
2. `ReadingView` replaces the detail text: large text, words already spoken in `ink`, the current word on a `tint` background, upcoming words in `secondary`. Below it, an "Up next" line with the next turn's speaker and first words.
3. VoiceOver reads the whole turn, not word by word.

Acceptance: build and tests green, including the new `wordIndex` test (0 → first word, 1 → last word, monotonic).

### U3 — Expanded player

1. Swiping up on the mini player (or tapping it) presents `ExpandedPlayer` full screen with `matchedGeometryEffect`/zoom transition.
2. Backdrop: port the look of Duplex `SpectrogramView` (`/Users/emmanuel/Dev/Tools/duplex/Duplex/Sources/DuplexUI/Components/SpectrogramView.swift`, read only — do not import or edit it): time left to right, frequency bottom to top, cells above 0.12 drawn at opacity 0.18 + 0.7·v, peak colour above 0.85, `blur(18)`, then a 38% black overlay. Feed it from an `AVAudioEngine` tap or `MTAudioProcessingTap` on the playing item; if that cannot be done without a new dependency, drive it from a deterministic per-turn seed and say so in the report.
3. Foreground: a mirrored waveform, then a lyrics stack — previous turn dimmed, current turn bold at 40 pt (iPad / unfolded) or 32 pt (folded) using `ReadingView`'s highlight, next two turns dimmed — and the transport (previous, play/pause, next, scrubber).
4. Swipe down dismisses.

Acceptance: build and tests green; the backdrop uses `Canvas` or `TimelineView`, not one view per cell.

### U4 — Duo postures and iPad mini

Use `onHingeChange(isEnabled:_:)` (exists in iOS 27.1+, see `STATE.md` Phase 0) to read the hinge state, wrapped in a `PostureLayout` that publishes one of `.flat`, `.book`, `.laptop`, `.tent`, `.folded`. The hinge runs along the long edge of the unfolded screen.

- `.flat` unfolded portrait/landscape: existing split view (list + reading view).
- `.book` (landscape, vertical hinge, half-open): list on the left pane, reading view on the right, nothing placed across the hinge zone (use the hinge frame from the context; Figma has it at x = 433 of 890).
- `.laptop` (portrait, horizontal hinge): top pane is the reading view with large text; bottom pane is the transport and a turn scrubber, like a keyboard deck. Nothing across the hinge (Figma y = 433 of 890).
- `.tent`: the outer (viewer) screen shows the compact reading view; the inner screen shows `TentCastView`, a full-screen, **unblurred**, high-contrast spectrogram (same renderer as U3 with blur 0 and no overlay) at full brightness to light the surface.
- iPad mini (744 × 1133 portrait): same split as iPad but the list column narrows to 300 pt in portrait; header actions stay right-aligned and visible.

Add a debug-only menu in Settings to force each posture so the simulator can show them.

Acceptance: build and tests green; each posture renders in the simulator via the debug menu (Claude checks); the hinge zone is empty in `.book` and `.laptop`.

### U5 — Cover screen and navigation chrome

The iPhone Duo cover screen has a system bar on the right edge, 84 pt wide (camera at the top, tabs at the bottom). The measured portrait safe area is top 0, left 0, bottom 34, right 84. The app must:

1. Use `TabView` with three tabs (Episodes — `list.bullet`, Projects — `folder`, Settings — `gearshape`) and no fourth tab, so the system draws them in the bar.
2. Put the `•••` menu (`ellipsis`) in `.toolbar` so it lands in the bar's button group, not inside the content.
3. Remove the app's own floating tab bar and More button on the cover screen.
4. The Episodes filter toolbar floats over the list (`safeAreaInset(edge: .top)` with glass), and the list has matching top padding so the first row is not covered.
5. Respect the safe area everywhere; nothing clips under the right bar. The portrait detail card must not overflow its width.
6. The tent viewer screen gets no tabs and no `•••`.

Acceptance: build and tests green; no hard-coded 84 or camera offsets in Swift (`grep -n "84" Sources/Views` is empty of layout uses).

### U6 — Visual verification (Claude)

On the iPad Pro 13 (M5), iPad mini, and iPhone Duo simulators, with argent: launch against the fixture server, screenshot each Figma frame's equivalent (light and dark), and put the screenshots next to the PNGs in `plans/Remote_Control/figma/`. Use `screenshot-diff` only as evidence, not as a pass gate — the Figma frames use sample data. Record results in `STATE.md` under a new "UI redesign" section and in `sessions.md`. Fix rounds go back to the session that owns the stage.

## Open questions for the operator

- The iPad mini right-edge markup from the review screenshots is still unexplained; U4 keeps the header actions right-aligned until it is clarified.
- Real spectrum data (audio tap) vs. seeded animation in U3: the brief asks for the tap and accepts the fallback if it needs a dependency.
