# UI fix round 14

Same rules as before (Duo only, iPad unchanged, no git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix14-build.log`). Frames from the operator's screen recording: `ui-fix14-rotation-frames.png` (one per second, cover display).

## 1. The outer display flips between the tent viewer and the old folded list while held in landscape
In the frames the closed phone is held landscape, and the UI alternates second by second between the tent viewer and the folded portrait list (frames 1, 4, 7, then 2, 3, 6). The closed landscape/portrait decision is not stable.
- Closed + landscape → tent viewer. Decide landscape from gravity with a margin: enter landscape when |g.x| > |g.y| + 0.25, leave when |g.y| > |g.x| + 0.25.
- Debounce: the new state must hold for 0.6 s before switching.
- Keep motion updates running whenever the hinge is closed. Check that nothing stops them, for example the round-6 "only while partial" rule.
- Never fall back to the folded list because gravity is nil or not yet available. Keep the previous posture until a reading arrives.
- Add unit tests: near-diagonal gravity must not flip, and a reading held under 0.6 s must not switch.

## 2. Tent light: keep the inner display on and draw to the outer display through the selfie camera
On hardware, the inner-camera approach did not light anything. The operator's approach: the app stays on the **inner** display, which becomes the light, and opens the **outer** selfie camera. The camera-capture scene accessory can then draw on the **outer** display, which becomes the viewer.

Implement it as a **Light mode** toggle (`lightbulb.max`) in the Duo toolbar group, shown when the app is on the inner display (flat, book or laptop). When it is on:
- The main scene shows `TentCastView`, full screen and full brightness: the audio-driven, unblurred spectrogram.
- Start the capture session on the outer selfie camera: `AVCaptureDeviceTypeBuiltInOuterUltraWideCamera`, falling back to a front camera that is not the inner one. Keep the small preview thumbnail; a tap on the light hides it.
- Register the camera-capture accessory with the **reading viewer** as its content (current turn, word highlight, play/pause), not the light. Set it enabled as soon as it is available.
- A tap anywhere on the light, or the toggle, turns Light mode off: stop the session, disable the accessory, restore the normal UI.
- HUD lines stay: chosen camera, capture state, accessory availability and enabled flag.

The operator will turn Light mode on, then fold the phone into a tent. If the system switches the app to the cover display anyway, the HUD will show it; leave the automatic tent logic as it is.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass. Report item → change.
