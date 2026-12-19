# UI fix round 10 (hardware test of rounds 8–9)

Same rules as before: Duo only, iPad unchanged; no git; no simctl; finish the build and tests (log `apple/ScriptCastRemote/logs/ui-fix10-build.log`). The screenshots are `ui-fix10-7/8/9/10.webp` in this folder; open them.

Poses now classify correctly on hardware (book, tent, closed tent).

1. **Status indicator**
   - Shots 7 (unfolded landscape) and 9 (book): the green dot floats on its own at the top right, above the system bar. Put it inside the right-hand system bar's button group, as the first item with the other glass buttons. It must not be a separate floating circle.
   - Shot 8 (unfolded portrait): the dot is off-centre and sits on a grey filled circle. Make it a Liquid Glass pill with a small status dot and the word "Connected" (or "Reconnecting" / "Offline"). No coloured or grey fill: `.glassEffect()` only, the same style as the toolbar capsule, vertically centred with that capsule in the top bar.
   - Tapping it still opens the Mac-name popover.
2. **Filter and search buttons** (shots 7, 9): move the glass group from the bottom-right of the turn list to the bottom-left. Keep it inside the list pane.
3. **No Surface light button in tent** (shot 10: closed, landscape, tent). Find out why and fix it.
   - Add HUD lines for:
     - camera authorization status (`AVCaptureDevice.authorizationStatus(for: .video)`);
     - whether `TentCaptureSession` is running;
     - the accessory registration's `isAvailable` / `isEnabled`.
   - Make sure the session actually starts in every tent case, including closed-landscape tent (shot 10) and partial tent. Request camera access the first time tent is entered if the status is `.notDetermined`.
   - Always show the Surface light button in tent. When the accessory is unavailable, show it disabled, with a one-line reason under it: "Camera access needed", "Camera session not running" or "System didn't offer a second screen". The operator can then see which case it is.

Acceptance:
- `** BUILD SUCCEEDED **` and posture tests pass.
- Report item → change.
- For item 3, say which condition you believe blocked it.
