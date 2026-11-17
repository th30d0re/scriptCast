# UI fix round 18: iPad, scroll under a floating glass player

Scope: **iPad only** (non-Duo branch). The Duo must not change. No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix18-build.log`.

Operator, on the iPad landscape screenshot: the three columns (Episodes, turns and detail) stop above the mini player, leaving an opaque band. Instead:
- All three scroll views extend to the bottom edge of the window. Their content scrolls underneath the player. Use `ignoresSafeArea(edges: .bottom)` on the column backgrounds and `.contentMargins(.bottom, <player height + 16>, for: .scrollContent)` on each scroll view, so the last row can still be scrolled clear of the player.
- The mini player becomes a floating **Liquid Glass** capsule over the content:
  - `.glassEffect(.regular, in: RoundedRectangle(cornerRadius: 28))`, with no opaque fill or background band behind it;
  - inset 16 pt from the left, right and bottom safe edges;
  - an overlay at the bottom (`.overlay(alignment: .bottom)` or a `ZStack`), not a `safeAreaInset` that reserves space.
- Its contents stay the same: speaker · turn, text, waveform, the ±15 and play buttons, and the grabber.
- With the Episodes column hidden (round 16), the player still spans the full content width.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, list the files touched, and confirm that no Duo path changed.
