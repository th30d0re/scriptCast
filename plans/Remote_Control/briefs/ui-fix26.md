# UI fix round 26: Duo folded portrait

Duo folded portrait only; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix26-build.log`. Screenshots: `ui-fix26-a.webp`, `ui-fix26-b.webp`.

1. **Remove the +15 skip button** from the system bar in folded portrait (circled in screenshot a). Keep play/pause. Other poses keep their transport as it is.
2. **Shift the player glass down so no space is wasted** (screenshot b). There is an empty band under the waveform: the glass extends to the bottom edge, but its content sits high.
   - Move the whole pane down so the waveform sits just above the home-indicator area, with about 8 pt below it.
   - Shrink the pane's height to its content plus the bottom safe-area inset. No empty band at the bottom.
   - Keep it flush with the bottom edge, with the 32 pt top corners.
   - Update the list's bottom scroll clearance to the new height.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report the changes.
