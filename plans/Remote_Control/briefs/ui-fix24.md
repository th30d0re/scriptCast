# UI fix round 24: Duo bottom player floats like the iPad's (correction to round 22, item 2)

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix24-build.log`.

The operator does **not** want the Duo player's glass to reach the screen edge. It should match the iPad's floating player:
- the same gap of about 8 pt to the bottom and side edges;
- corners concentric with the display corners (the same concentric shape or radius as round 22 used on the iPad);
- in landscape and book it still sits only under the detail pane (round 21), with the same 8 pt gap to the pane's edges and the bottom.

Remove round 19's "extend into the bottom safe area" for the Duo. Keep the content padding sensible, so the waveform is not cramped. Adjust the bottom scroll clearance to match. The iPad is unchanged.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report the changes.
