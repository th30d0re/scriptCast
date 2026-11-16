# UI fix round 8: second hardware test (iPhone Duo only)

Same rules as rounds 4–7: Duo only, iPad unchanged; no git; no simctl; finish builds (log `apple/ScriptCastRemote/logs/ui-fix8-build.log`). You may edit `Resources/Info.plist` for item 6 only (add `NSCameraUsageDescription`). Screenshots: `plans/Remote_Control/briefs/ui-fix8-unfolded-landscape.webp` and `ui-fix8-unfolded-portrait.webp`. Open both.

## A. Folded (closed)
1. **Folded closed and landscape:** show the tent viewer UI, never the old folded list layout. Closed + landscape (|gravity.x| > |gravity.y|) → `.tent` viewer, whatever the motion history. Closed + portrait stays the current folded UI, which the operator is happy with.

## B. Unfolded landscape (first screenshot)
2. Remove the Connected pill and Mac name from the top. Add a small glass **status dot** as its own item in the right-hand system bar's button group (green when connected, amber when reconnecting, red when unreachable). Tapping it shows a popover with "Connected · <Mac name>" (or the error state).
3. With that row gone, push content up to use the full height. Let the panes extend down past the bottom safe area (`ignoresSafeArea(edges: .bottom)` on the pane backgrounds and scroll content; nothing tappable is placed there). Move the right pane closer to the system bar: about 8 pt from the trailing safe edge.

## C. Unfolded portrait (second screenshot)
4. Remove the turn list's top filter bar (All speakers + Search). Replace it with two glass buttons at the bottom-right of the turn list: a speaker filter (`person.2`, opens the speaker menu) and search (`magnifyingglass`, expands a search field). Use one glass group.
5. Remove the floating play/+15 pill at the bottom (crossed out in the screenshot); the transport in the centre band is the one to keep. Also check that no other duplicate transport remains in this layout.
6. Put a glass **Connected** pill in the top bar, in line with the existing glass toolbar capsule. Tapping it shows the Mac name, using the same popover as item 2. Remove the Mac-name subtitle row.

## D. Tent
7. **Laptop now shows the tent inner light — wrong.** Round 7 loosened `classify` so far that laptop reads as tent. Laptop = partial hinge, horizontal division, the bottom half roughly flat (gravity mostly along the bottom panel's normal) and the top half upright. Tent = partial hinge with the hinge as the highest point and neither half flat. Add a guard: if the active display is upright for reading (gravity along −y in the screen frame, |g.y| > 0.6), it is never tent. Add test vectors for laptop at 90°, 110° and 130° that must classify as laptop. The operator will send sensor-HUD screenshots of real tent and laptop values to tune further.
8. **Surface light on the inner display, using the camera-capture scene accessory** (iOS 27.1). See `UIKit/UISceneAccessory.h`: `+[UISceneAccessory cameraCaptureSceneAccessoryWithConfiguration:]` (Swift `UISceneAccessory.cameraCapture(sceneConfiguration:)`), registered with `UIViewController.registerSceneAccessory(_:)`; `UISceneAccessoryRegistration` exposes `isAvailable` and `isEnabled`. The role is `UIWindowSceneSessionRoleCameraCaptureAccessory`. SwiftUI also has `SceneAccessoryContent` (check the SwiftUI swiftinterface for the public API and prefer it if it exists).
   - Content in the accessory is shown only while the app is in the foreground and has an active `AVCaptureSession`. The system decides where it appears.
   - In tent, start a minimal capture session (any camera, no preview layer drawn and no frames saved; stop it as soon as tent ends) and register the camera-capture accessory whose scene shows `TentCastView`.
   - Keep the reading viewer in the main scene. Whichever display the system gives the accessory, the light goes there; if that turns out to be the same display as the viewer, the operator will tell us.
   - Add `NSCameraUsageDescription`: "scriptCast uses the camera only to light the inner screen in tent mode. Nothing is recorded."
   - Show the Surface light button only when the registration reports `isAvailable`, and make it toggle `isEnabled`.
   - Report the exact APIs you used.

Acceptance: `** BUILD SUCCEEDED **`; posture tests pass, including the new laptop vectors. Report item → change.
