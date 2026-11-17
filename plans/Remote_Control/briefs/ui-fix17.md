# UI fix round 17: Duo regression, the waveform player is gone in unfolded landscape and book

Same rules as before (Duo only, iPad unchanged, no git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix17-build.log`). Screenshots: `ui-fix17-flat-landscape.webp` (unfolded, flat, landscape) and `ui-fix17-book.webp` (book pose).

In both poses there is no waveform player at the bottom any more; the circled area shows only "Up next" text. Round 7 removed the mini player from **unfolded portrait**, where the centre band replaced it, but the removal leaked into unfolded landscape and book.

- Restore the bottom waveform player in unfolded landscape and book: speaker · turn on one line, the turn text on one line, and the real-waveform scrubber.
  - It spans the full content width at the bottom, inset by the safe area, as in round 8 (panes extend under it).
  - Tapping it or swiping up opens the expanded player.
  - Play/pause and +15 stay in the system bar (round 5), so the player has no transport buttons of its own.
- The "Up next" block in the detail pane stays, but must end above the player. Apply the player with `safeAreaInset(edge: .bottom)` on the outer layout so both panes get the inset.
- Unfolded **portrait** (laptop layout) stays as it is, with no mini player.
- Add a short code comment at the layout switch listing which Duo postures show the bottom player: folded, flat landscape and book yes; flat portrait and laptop no.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass. Report item → change.
