# Bitrig prompts — scriptCast Remote UI redesign

Paste one stage at a time, in order (U1 → U5). Attach the listed PNGs from `plans/Remote_Control/figma/` with each one. Every prompt starts with the shared context block.

---

## Shared context (paste at the top of every stage)

You are working on scriptCast Remote, an existing SwiftUI app (Swift 6, iOS 27 SDK) for iPad, iPad mini and iPhone Duo (a foldable iPhone). It plays and edits podcast episodes that come from a Mac over a WebSocket. Do not change networking, the protocol (`Protocol/Messages.swift`, `Net/RemoteClient.swift`) or `AppModel` beyond what a stage asks for.

Design language: iOS 27 Liquid Glass. Use the system's own pieces: `glassEffect`, `GlassEffectContainer`, `.buttonStyle(.glass)`, `TabView`, `.toolbar`, `safeAreaInset`. Never draw a fake status bar, camera cut-out or tab capsule; let the system place bars.

Colour tokens (Light / Dark), defined once in `Views/Design.swift` and used everywhere: canvas, surface, ink, secondary, line, accent, tint, glass. No colour literals in views. Radii: card 20, capsule full. Spacing: 8, 12, 16, 20, 24.

The `Turn` model has `speaker`, `text`, `startMS`, `endMS` (`durationMS`). Playback goes through `Audio/TurnPlayer.swift` (AVPlayer; `select`, `toggle`, `next`, `previous`, `skip(seconds:)`).

Constraints: no new package dependencies; `UIBackgroundModes` stays `audio` only; no App Transport Security keys; keep VoiceOver labels on every control. Keep the app building and the existing `ProtocolFixtureTests` passing.

---

## U1 — Tokens and mini player

Attach: `components/189-1995_components-and-connection-states.png`, `ipad/189-1955_ipad-landscape-light.png`, `ipad/189-1975_ipad-landscape-dark.png`.

1. In `Design.swift`, define the eight colour tokens for Light and Dark, plus the radii and spacing. Replace hard-coded colours in `TurnTable.swift`.
2. Add `MiniPlayer.swift`: a glass capsule pinned to the bottom with `safeAreaInset(edge: .bottom)`. It holds a grabber, the speaker and turn title, play/pause, next, and a live waveform (`WaveformBars.swift`, about 40 bars that follow playback progress and stay still when paused).
3. Remove the inline play buttons from `TurnRow` and the transport from `SelectedTurn`. The mini player becomes the only transport. Tapping a row still selects and plays that turn.

Done when: the app builds, there are no colour literals in the touched views, and `skip(seconds:)` is called only from the mini player.

---

## U2 — Reading view with word highlighting

Attach: `ipad/189-1955_ipad-landscape-light.png`, `ipad/189-1961_ipad-portrait-light.png`, `ipad/189-1981_ipad-portrait-dark.png`.

There are no word timings. Highlight by proportion:
- split the turn into words and give each a weight of its character count + 1;
- map `currentTime / duration` onto the cumulative weights.

Put this in a pure function `wordIndex(progress: Double, words: [String]) -> Int` and add a unit test: 0 → the first word, 1 → the last word, monotonic in between.

1. `TurnPlayer` publishes `currentTime`, updated by a periodic time observer at 10 Hz. Change nothing else in it.
2. Add `ReadingView.swift`, which replaces the detail text in `SelectedTurn`:
   - large type;
   - spoken words in `ink`, the current word on a `tint` background, upcoming words in `secondary`;
   - below the text, an "Up next" line with the next turn's speaker and its first words.
3. VoiceOver reads the whole turn as one element.

---

## U3 — Expanded player

Attach: `iphone-duo/191-5769_folded-expanded-player.png`, `iphone-duo/191-6132_unfolded-expanded-player.png`.

1. Tapping the mini player, or swiping up on it, opens `ExpandedPlayer` full screen with a zoom or matched-geometry transition. Swiping down dismisses it.
2. Backdrop (`SpectrogramBackdrop.swift`), drawn with `Canvas` inside a `TimelineView`, not one view per cell:
   - a scrolling spectrogram: time left to right, frequency bottom to top;
   - only cells above 0.12 are drawn, at opacity 0.18 + 0.7·v, in the accent colour, switching to a brighter peak colour above 0.85;
   - then `blur(18)` and a 38% black overlay.
   Feed it from an audio tap on the playing item if that works without a dependency. Otherwise animate it from a seed per turn, and leave a comment saying so.
3. Foreground, top to bottom:
   - a mirrored waveform;
   - a lyrics stack: the previous turn dimmed; the current turn in bold at 40 pt (32 pt on the folded phone) with `ReadingView`'s word highlight; the next two turns dimmed;
   - the transport: previous, play/pause, next, and a scrubber.

---

## U4 — iPhone Duo postures and iPad mini

Attach: every `iphone-duo/190-*`, `191-5173*`, `191-6856*`, `191-5366*`, `191-7052*`, `191-5378*`, `193-*` PNG, and all four `ipad-mini/*` PNGs.

Read the hinge with `onHingeChange(isEnabled:_:)` (iOS 27.1+). Wrap it in `PostureLayout.swift`, which publishes `.flat`, `.book`, `.laptop`, `.tent` or `.folded`. The hinge runs along the long edge of the unfolded screen. Never place content across the hinge area; use the hinge frame the context reports.

- `.flat`: the current split, with the list beside the reading view.
- `.book`: landscape, half-open, vertical hinge. The list goes on the left pane and the reading view on the right.
- `.laptop`: portrait, horizontal hinge. The top pane shows the reading view in large type. The bottom pane holds the transport and a turn scrubber, like a keyboard deck.
- `.tent`: the outer (viewer) screen shows a compact reading view. The inner screen faces the table and shows `TentCastView`: the U3 spectrogram, full screen, with no blur, no overlay, high contrast and full brightness, so it lights the surface.
- iPad mini (744 × 1133 portrait): the same split as iPad, with a 300 pt list column in portrait. The header buttons stay right-aligned and fully visible.

Add a debug-only picker in Settings that forces each posture, so each one can be checked in the simulator.

---

## U5 — Cover screen and navigation chrome

Attach: `iphone-duo/189-1971_folded-portrait-light.png`, `189-1991_folded-portrait-dark.png`, `190-5227_folded-landscape-light.png`, `191-6740_folded-landscape-dark.png`, `191-5366_tent-viewer-light.png`.

On the iPhone Duo cover screen, the system draws a bar 84 pt wide on the right edge: the camera at the top, the button group under it, and the tabs at the bottom. The measured portrait safe area is top 0, left 0, bottom 34, right 84. Do not hard-code any of these numbers; rely on the safe area and the system bars.

1. A `TabView` with exactly three tabs: Episodes (`list.bullet`), Projects (`folder`) and Settings (`gearshape`).
2. The `•••` menu (`ellipsis`) goes in `.toolbar`, so the system puts it in the bar's button group.
3. Remove the app's own floating tab bar and More button.
4. The Episodes filter bar floats over the list in glass, via `safeAreaInset(edge: .top)`, and the list's first row is not covered.
5. Nothing clips under the right bar. The detail card in portrait fits its width without overflowing.
6. The tent viewer screen has no tabs and no `•••`.
