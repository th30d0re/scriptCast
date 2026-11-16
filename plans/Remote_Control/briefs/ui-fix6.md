# UI fix round 6: tent pose (iPhone Duo only)

Same rules as rounds 4–5: Duo only, iPad unchanged; no git; no simctl; finish builds (log `apple/ScriptCastRemote/logs/ui-fix6-build.log`). Owned: `Sources/Views/PostureLayout.swift`, `TentCastView.swift`, `ContentView.swift`, `CompactReadingView.swift`, `SpectrogramBackdrop.swift`, `SettingsView.swift`, `Design.swift`, pbxproj. Tests: `Tests/PostureLayoutTests.swift`.

## 1. Tent is never detected on the real device (operator report)
`PostureContext.classify` returns `.tent` only for a partial hinge with **no** division. On the real Duo, a tented phone (inverted V, hinge on top, inner screen facing down/inward, cover facing the user) still reports a division, so it lands in `.laptop`/`.book`. The hinge angle alone cannot tell tent from laptop: they differ in orientation.
- Add a `MotionPosture` helper using `CMMotionManager.deviceMotion` gravity (no permission needed; update ~10 Hz, run only while the hinge is partial, stop otherwise).
- Classify a partial hinge as follows:
  - **tent:** the hinge is the highest point, so both halves slope down away from it, and gravity in the screen's coordinate space points away from the hinge line in the half the app is drawn on.
  - **laptop:** the hinge axis is horizontal and one half lies roughly flat (|gravity.z| > 0.8 for that half).
  - **book:** the hinge axis is vertical.
  - Choose thresholds with hysteresis, e.g. enter tent at 0.6 and leave it at 0.4, so it doesn't flicker.
- Also use the tent result when the cover display is the active one (no division), as now.
- Make `classify` a pure function of `(status, angle, division, gravity)` and add unit tests in `PostureLayoutTests` for tent, laptop, book, flat and folded, using representative gravity vectors.
- Add a DEBUG-only HUD, switched on in Settings › Layout preview › "Show posture sensors", that overlays hinge status, angle, division rect, gravity xyz and the classified posture in small monospaced text. If detection is still wrong on hardware, the operator will screenshot it.

## 2. Tent viewer shows the wrong turn
In the forced Tent preview, the viewer showed "Turn 95 of 96" while turn 1 was playing. The viewer must show the turn the player is currently on (`player.currentTurnID`) and follow it as playback advances.

## 3. Tent inner light must follow the audio
`TentCastView` draws a static seeded pattern. When the tent is detected and audio is playing, drive the unblurred high-contrast spectrogram from the real audio of the current turn: reuse `TurnWaveform`'s downloaded WAV, compute a short-time magnitude spectrum per column with `vDSP` FFT (about 64 frequency bins), and scroll it with playback time. When paused, freeze it. When the inner display is the active one in tent, show it automatically, full screen and full brightness (`UIScreen.main.brightness` is not available per-scene; just use pure white/accent cells on black). Keep the Surface light button as a manual fallback.

## 4. Tent viewer text size
The viewer's reading text is about 40 pt on the cover, so only three or four words fit per line. Use the same size as the Duo detail pane: 22 pt below a 500 pt width, otherwise 26 pt.

Acceptance: `** BUILD SUCCEEDED **`, the posture tests pass in the test build, and the report maps each item to its change. Say plainly that item 1 can only be verified on hardware.
