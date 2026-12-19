# UI fix round 21: Duo bottom player spans the detail pane only (correction to round 19)

Duo only, iPad unchanged; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix21-build.log`. Screenshot: `ui-fix21-duo-player.webp` (Duo unfolded landscape; the circled area is where the player should be).

Round 19 misread the request. The operator wanted the player pushed **right**, away from the turn list, not stretched left across it. Now it covers the turn list column and its filter/search buttons.

- In Duo flat landscape and book, the bottom player sits **only under the detail (right) pane**: from the detail pane's leading edge to the system bar, aligned with the detail card's left edge.
- The turn list column runs to the bottom with nothing over it. Its filter/search glass group goes back to its own bottom-left position, so undo round 19's raise by `duoBottomPlayerClearance` for this layout.
- Keep round 19's "down": the player sits on the bottom edge and extends into the bottom safe area.
- Only the detail pane's scroll view gets the player clearance.
- In book pose, the detail pane is the right half, past the hinge. The player must stay within the right half and never cross the hinge.
- Folded portrait is unchanged: the player stays full width there.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change.
