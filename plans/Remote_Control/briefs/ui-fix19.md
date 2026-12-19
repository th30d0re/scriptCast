# UI fix round 19: Duo bottom player position (flat landscape and book)

Duo only, iPad unchanged; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix19-build.log`. Screenshot: `ui-fix19-duo-player.webp` (Duo unfolded landscape).

The operator wants the bottom player pushed **left and down**:
- **Down:** it currently floats with a gap above the bottom edge and covers the turn list's filter/search buttons. Anchor it to the bottom: let it extend into the bottom safe area (`ignoresSafeArea(edges: .bottom)` on the player's background), with its content padded only by the bottom inset plus 8 pt.
- **Left:** start it at the left content edge (the leading safe edge plus 8 pt), aligned with the turn list column, and run it to the system bar on the right. Reduce the internal leading padding so the speaker line and the text start about 16 pt from the player's edge.
- **Filter/search glass group:** it must sit **above** the player, not underneath it. Raise it by the player's height, or place it at the bottom of the list's safe area that the player inset creates.
- Keep the player as Liquid Glass, with the same contents: speaker · turn, text and real-waveform scrubber. Tap or swipe up opens the expanded player.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change, and confirm the iPad is untouched.
