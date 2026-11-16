# UI fix round 4 — operator's annotated screenshots (iPhone Duo only)

## SCOPE: iPhone Duo only
Every screenshot is the iPhone Duo (folded cover screen and the unfolded poses). The operator has given NO feedback on iPad or iPad mini. iPad and iPad mini must look and behave exactly as they do now. Gate every change on the Duo: add a single `DeviceKind.isDuo` helper (e.g. a `UIDevice`/screen check or the existing hinge/posture availability, documented in a comment) and branch on it. Where this brief says "On iPad …", ignore it: leave iPad untouched. The orchestrator diffs the iPad code paths against a snapshot taken before this round.

Same PROHIBITIONS as `ui-fix1.md` (no git, no simctl, finish builds; log `apple/ScriptCastRemote/logs/ui-fix4-build.log`). Owned: `apple/ScriptCastRemote/Sources/ContentView.swift`, `Sources/Views/*`, `Sources/Audio/TurnPlayer.swift`, `project.pbxproj`. Screenshots: `/Users/emmanuel/.claude/uploads/ebf2d86d-10fa-4763-9f3a-370e1997c88f/` (`992eaa58`, `857495b4`, `2da5e850`, `06dfeb8a`, `d5566a8c` `-image.png`) — open them.

These are from a real iPhone Duo, unfolded (portrait and landscape). On that screen the system draws a vertical bar on the right edge: status at the top, then a toolbar button group, then tabs at the bottom.

## 1. Actions belong in the system's vertical bar, not in a header capsule (shots 3 and 5)
On the unfolded Duo, Choose episode, Pair, Reload, Jobs and Settings are drawn inside the app's own header capsule. Move them to separate `ToolbarItem`s, as the folded cover screen already does (shot 2 shows that rail is correct), so the system places them in its right-hand bar. Keep the capsule only for the `Connected` pill and the Mac name, or drop it if the bar has room. No app-drawn button rows that duplicate a system bar.

## 2. Episode title goes in the navigation bar (shot 3)
The big `iphone-duo-ov` title sits under the header and gets clipped (`iphone-d…`, `phone-duo-ov` with the first letter cut). Make it the navigation title (inline), on the same row as the header; remove the separate large title. Also remove the stray clipped `s` / `e` text at the left edge (a header or sidebar label rendered off-screen).

## 3. Turn filter bar wraps letter by letter (shots 1, 3, 5)
In the turns column the toolbar shows `Episodes`, `All spea kers` and `Searc…` squeezed so text breaks mid-word. Fix it:
- remove the `Episodes` button from this bar (choosing an episode is a toolbar action now);
- the speaker picker is a single-line capsule (`lineLimit(1)`, `fixedSize()`);
- search fills the rest; below ~280 pt available width, collapse search to an icon button that expands.

## 4. Reading text is too large in the detail pane (shots 3, 5, "needs smaller font")
Detail-pane reading text: about 22 pt when the pane is narrower than 500 pt, 26 pt otherwise (not the current ~40). Line spacing 6. The expanded player keeps its larger size.

## 5. Mini player transport goes into the system bar on Duo (shot 1)
On the Duo (folded and unfolded), put play/pause and skip-forward-15 as toolbar items in the system's vertical bar (`ToolbarItemGroup` placed at the bottom of the bar, e.g. `.bottomBar` or the placement that lands next to the tabs). The mini player then keeps only the title, text and waveform and becomes shorter. iPad: unchanged. The mini player should span to the right edge of the content (shot 5: it stops short of the right edge).

## 6. Expanded player: one real-waveform scrubber, transport to the right (shot 4)
- Yellow: the waveform and the slider underneath it are redundant. Remove the `Slider`. The waveform *is* the scrubber: drag or tap on it to seek; the played part is drawn in accent, the rest dimmed; elapsed / remaining times stay under it.
- It must be the real waveform of the turn audio, not a generated pattern. Add `TurnWaveform.swift`: download the turn WAV once (the same URL the player uses, through `URLSession` to a cache file), read it with `AVAudioFile`, and reduce to N peak values (N = bar count for the width, e.g. one bar per 4 pt) by taking the max absolute sample per bucket. Cache peaks per turn id in memory. Show a flat placeholder until ready. Use the same peaks in the mini player's `WaveformBars` (replace its fake bars too).
- Red: in landscape (width > height), the transport row (previous, −15, play, +15, next) moves to the right-hand side, beside the waveform, rather than centred beneath it. In portrait keep it centred under the waveform.

## Acceptance
- `** BUILD SUCCEEDED **`, tests compile.
- `grep -rn "Slider(" Sources/Views/ExpandedPlayer.swift` empty.
- No random or seeded bar heights left in `WaveformBars.swift` / `ExpandedPlayer.swift` (`grep -n "random\|seed\|sin(" ` shows none used for bar heights).
- Report item → change, and anything you could not place where asked (for example, if a toolbar placement does not land in the Duo's vertical bar, say which placement you used).
