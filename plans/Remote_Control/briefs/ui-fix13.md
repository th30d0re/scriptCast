# UI fix round 13

Same rules as before (Duo only, iPad unchanged, no git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix13-build.log`). Screenshot: `ui-fix13.webp`.

1. **Double glass on the portrait Connected pill.**
   - The pill has its own `glassEffect` and also sits inside the toolbar's glass capsule, so it shows two layers.
   - Remove the pill's own glass and fill. Inside the toolbar group it should be plain content: the status dot plus "Connected", styled like its neighbours.
   - Keep the popover on tap.
2. **Tent must use the under-display camera on the folding (inner) screen**, not the back camera. The operator says this is the camera that has to be open for the trick to work.
   - Enumerate every video device with `AVCaptureDevice.DiscoverySession` (all device types, positions `.front`, `.back` and `.unspecified`).
   - Show them in the sensor HUD, one line each: `localizedName`, `deviceType`, `position`, `uniqueID` (shortened). The operator can then screenshot the real list.
   - Pick the camera for tent in this order:
     1. a front-position device whose name or type indicates the inner or under-display camera;
     2. otherwise the front camera that is not the one beside the cover display, if two front cameras exist;
     3. otherwise the default `.front` camera.
   - Show the chosen device in the HUD as `tent cam <name>`.
   - Keep the live preview thumbnail, the session state lines and the accessory lines.
   - If the SDK has an explicit API for the inner or under-display camera (search the AVFoundation headers for "under", "inner", "fold", "display"), use it and report it.

Acceptance:
- `** BUILD SUCCEEDED **`, posture tests pass.
- Report item → change, and what the AVFoundation header search found.
