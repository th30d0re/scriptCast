# UI fix round 11 (replaces the earlier draft: do NOT remove the camera code)

Same rules as before: Duo only, iPad unchanged; no git; no simctl; finish the build and tests (log `apple/ScriptCastRemote/logs/ui-fix11-build.log`). Screenshot: `ui-fix11.webp`.

## 1. Actually open the camera in tent so the camera-capture accessory becomes available
The operator's point: the system offers the camera-capture scene accessory only when the app really has the camera open. A headless `AVCaptureSession` with nothing attached is not enough, and on hardware the accessory has never been available.

In tent:
- Configure a real session in `TentCaptureSession`:
  - `AVCaptureDeviceInput` for the back wide camera, falling back to any video device;
  - an `AVCaptureVideoDataOutput` that drops frames;
  - `sessionPreset = .low`.
- Start it with `startRunning()` on a background queue.
- **Show the live camera** in the tent viewer: a small `AVCaptureVideoPreviewLayer` thumbnail (about 120×90 pt, rounded, bottom-left), so the camera is visibly open.
- Observe `AVCaptureSession.isRunning` (KVO) and the `.AVCaptureSessionRuntimeError` / `.AVCaptureSessionWasInterrupted` notifications. Show them in the HUD: `capture running|stopped|interrupted(<reason>)|error(<code>)`.
- Register the camera-capture accessory, as now, and set `isEnabled = true` as soon as `isAvailable` becomes true.
- Stop the session and remove the preview when tent ends.

Also check:
- `Info.plist` has `NSCameraUsageDescription`. Keep it.
- The app scene supports the accessory. If the SwiftUI `CameraCaptureAccessory` content needs a `UISceneConfiguration` / scene delegate declared in `Info.plist` (`UIApplicationSceneManifest` → a role for `UIWindowSceneSessionRoleCameraCaptureAccessory`), add it. Read `UISceneAccessory.h`, `UIWindowScene.h` and the SwiftUI swiftinterface for the requirement.

Report what the SDK says is required, and which of those requirements were missing before.

## 2. Status dot still floats in unfolded landscape
In the screenshot it is a separate circle beside the camera, above the system bar.
- Put it in the **same** `ToolbarItemGroup`, with the **same** placement, as list / QR / reload / hammer / gear, as the first button.
- Use a plain `Button` with a `circle.fill` icon tinted by status. No custom glass and no frame.
- Report the exact placement.

Acceptance: `** BUILD SUCCEEDED **`, posture tests pass. Report item → change.
