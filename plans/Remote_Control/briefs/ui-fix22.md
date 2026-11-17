# UI fix round 22

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix22-build.log`. Round 21 is correct; keep it. Screenshots: `ui-fix22-ipad.webp`, `ui-fix22-duo-folded.webp`.

## 1. iPad: the floating player's corners match the screen corners
- Move the floating glass player down, so that its bottom corners are concentric with the iPad's rounded display corners, with a small even gap of about 8 pt to the bottom, left and right screen edges.
- Use the system's concentric shape if available (`ConcentricRectangle` / `.containerConcentric` corner style in the iOS 26+ SDK; check the SwiftUI swiftinterface). Otherwise use a radius equal to the display corner radius minus the gap.
- The columns' bottom scroll clearance follows the player's new position.
- iPad only.

## 2. Duo: bottom player needs vertical padding
On the Duo, round 19 pushed the player's content down so it touches the bottom of the screen.
- Keep the glass extending to the edge.
- Pad the content above the bottom safe-area inset by about 12 pt, so the waveform does not touch the screen edge.
- Applies to every Duo pose that shows the bottom player.

## 3. Duo folded, closed, portrait (second screenshot)
- Move the speaker filter and search buttons out of the bottom-left floating glass group into the **top bar**, next to the episode title, as toolbar items (`.topBarTrailing` or `.primaryAction`).
  - Search expands a search field in the navigation bar (`.searchable` with a toolbar search button, or a custom expanding field).
  - Remove the floating group in this pose.
- The background must fill the whole screen past the safe areas in both directions: the canvas behind the right-hand system bar and under the status area is a different colour now. Apply `Design.canvas.ignoresSafeArea()` to the root background of this layout and to the list's scroll background.
- Folded closed portrait only. Leave the other poses as they are.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change.
