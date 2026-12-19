# UI fix round 7: operator test on the real iPhone Duo

Same rules as rounds 4–6: Duo only, iPad unchanged; no git; no simctl; finish builds (log `apple/ScriptCastRemote/logs/ui-fix7-build.log`). Screenshot: `plans/Remote_Control/briefs/ui-fix7-expanded-folded.jpg` (folded expanded player, current turn cut off).

The operator ran round 6 on hardware. Tent detection works and the folded portrait screens look right. Fix:

## A. Tent
1. **Tent fires only when half-folded AND lying down.** Loosen it: any partial hinge where the hinge is the highest point counts as tent, whether or not the edges rest on a surface. Re-tune `classify` thresholds and update the tests.
2. **Closing the phone while still in tent orientation drops to the normal folded UI, which is unreadable in that orientation.** When the hinge goes to closed and the gravity still matches the tent orientation (the phone is upside down or on its side the way the tent cover was), keep the tent viewer UI. Leave tent only when the orientation returns to normal portrait. Use hysteresis.
3. **Surface light lights the outer screen, not the inner one.** In tent the app is on the outer (viewer) display, so `fullScreenCover` draws there. Investigate in the iOS 27.x SDK whether the app can present a scene on the inner display while the cover is active (`UIWindowScene` display roles, `UISceneSession` roles for a second display, anything hinge/Duo-specific next to `onHingeChange`/`UIHingeInteraction`). If it can, show `TentCastView` on the inner display automatically in tent. If it can't, hide the Surface light button whenever the app is on the outer display, and say so in the report with the API evidence (file:line in the SDK headers or swiftinterface).

## B. Expanded player, folded portrait (screenshot)
4. Text of the current turn is cut off ("on launch day" clipped).
   - Move the transport (previous, −15, play/pause, +15, next) into the system's right-hand vertical bar as toolbar items, as the mini player already does.
   - Put the waveform scrubber at the very bottom, through the bottom safe area (`ignoresSafeArea(edges: .bottom)` on the waveform only). It's decorative there and still scrubbable.
   - Fit the whole current turn: start at 28 pt and step down to a minimum of 20 pt until it fits the available height (`ViewThatFits` over sizes or a measured fit). No clipping.

## C. Expanded player, unfolded landscape
5. Content starts with a gap on the left and stops well short of the safe zone on the right; the top padding is too large. Hug the safe area: about 16 pt from the leading safe edge and from the trailing safe edge (respecting the system bar), and about half the current top padding.

## D. Book pose (partial, landscape)
6. Move the left pane (turn list) a little to the left: reduce its leading inset to about 12 pt from the safe edge. Leave the right pane as is.

## E. Unfolded portrait (flat): use the laptop layout
7. The current flat-portrait layout repeats the first turn three times (list row, detail, mini player) and wastes space. Replace it with the laptop-pose layout regardless of hinge angle:
   - the reading view on top;
   - the turn list as plain turns at the bottom.
8. In this layout:
   - remove the mini player and its swipe-up, since expanding leads to the same view;
   - remove the extra play/skip buttons under the transcript;
   - put the transport (previous, −15, play/pause, +15, next) as Liquid Glass controls in the centre band between the two halves, where the laptop deck controls sit.
9. Remove the `Slider` and the separate waveform from the laptop deck and this layout. Use the same real-waveform scrubber as the other poses, so there's one scrubber.
10. Put the Connected pill into the top navigation bar, with the Mac name as a small subtitle under the title. Remove the separate status row to free vertical space.

Acceptance:
- `** BUILD SUCCEEDED **`, posture tests pass, `grep -rn "Slider(" Sources/Views` is empty for Duo paths.
- Report item → change. For item 3, report the SDK finding.
