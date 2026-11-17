# UI fix round 27: Duo folded portrait player, waveform on top

Duo folded portrait only; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix27-build.log`.

Round 26 did not fix it: there is still wasted space at the bottom of the flush player. New layout, from the operator:
1. **Waveform first**, at the top of the glass pane, just under the grabber. It is the interactive scrubber, so it must stay clear of the bottom safe area.
2. **Then the speaker · turn line, and the turn text below it.** These are not interactive, so they may run down into the bottom safe area, past the home indicator. Do not reserve empty space for the safe area: the text block fills it.
3. The pane stays flush with the bottom edge, full width, with 32 pt top corners. Its height is the grabber, the waveform, the speaker line and the text (up to two lines), and it extends under the home indicator with no empty band.
4. Tap or swipe up still opens the expanded player. Make sure the text area passes taps through to that, and the waveform keeps its scrub drag.
5. Update the list's bottom scroll clearance to the visible pane height above the safe area.

Other poses (landscape and book floating player, iPad) are unchanged.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report the changes.
