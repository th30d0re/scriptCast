# UI fix round 25

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix25-build.log`. Screenshots: `ui-fix25-ipad-expanded.webp`, `ui-fix25-duo-folded.webp`.

## 1. iPad expanded player cuts off the current turn
In the iPad expanded player, the last line of the current turn is clipped ("long enough to measure the" is cut in half). The current turn must always show in full:
- reuse the Duo's fit logic (round 7: `ViewThatFits` over font sizes stepping down to a minimum), with a size range suited to the iPad (about 44 → 28 pt);
- or, if it still does not fit at the minimum, let the current turn's block grow and scroll.

Never clip a line in half. iPad only.

## 2. Duo bottom player shape per pose (correction to round 24)
- **Folded portrait:** the player sits **flush with the bottom of the display**, full width, with no 8 pt float gap (as in round 19). Content keeps about 12 pt of bottom padding.
- **Flat landscape and book:** keep round 24's floating style: an 8 pt gap, concentric corners, and only under the detail pane.
- **Increase the corner radius** of the Duo player in both styles. For flush, the top corners are about 32 pt; for floating, use a concentric shape whose outer radius matches the display corner.

## 3. Duo folded: duplicate transport in the system bar
The right-hand bar shows play and +15 **twice** (screenshot 2: two play buttons and two +15 buttons). The `DuoPlaybackToolbar` is probably added at two levels: the outer `TabView` and the inner `NavigationStack`. Keep exactly one set.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change.
