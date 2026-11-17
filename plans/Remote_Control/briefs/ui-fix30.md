# UI fix round 30: Duo folded portrait polish

Duo folded portrait only; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix30-build.log`. Screenshots: `ui-fix30-35.webp` (Settings, the reference spacing), `-36` (turn list), `-37` (Episodes), `-38` (Episodes, annotated).

1. **Gap to the system bar.** On Settings, the gap between the content's trailing edge and the right-hand system bar is right. On the turn view and Episodes, the cards and the bottom player run too close to the bar (the arrows show it). Use the same trailing inset as the Settings list (read it off Settings' inset-grouped layout, and use one shared constant) for the turn cards, the episode cards and the bottom player. The leading inset stays as Settings has it too.
2. **Status dot on Episodes.** Add the connection status dot as the first item of the Episodes view's bar group (above or with QR and hammer), as on the other screens.
3. **Remove the Tailscale section** from the Episodes list. When the app is not connected or has no endpoint, show a short inline note instead: "Set up Tailscale on this device and your Mac to connect", with a button to Settings. Show nothing when connected.
4. **Bottom player:**
   - **Remove the extra background behind it:** there is a second, lighter rectangle behind the glass pane. Only the glass pane may remain.
   - **Grabber:** move it up to the very top of the pane, about 6 pt from the top edge.
   - **Waveform:** move it up right under the grabber, and make it taller (about 36–40 pt instead of the current height).
   - Speaker line and text stay below, as in round 27.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change with the inset value used.
