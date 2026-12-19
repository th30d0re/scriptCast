# UI fix round 2

Same PROHIBITIONS as `ui-fix1.md` (no git, owned files only, no simctl, finish the build before you report; build log `apple/ScriptCastRemote/logs/ui-fix2-build.log`). This round you may also edit `AppModel.swift` for item 1.

The orchestrator ran round 1 on the Duo and iPad simulators against the live server. The layout is much closer. Fix these:

1. **Sample data hard-coded (blocker).** `ContentView.swift:237` shows `alex@scriptcast.studio` and `:265` shows `Alex’s Mac Studio`. These are Figma placeholders. Never ship sample data. Replace them:
   - Mac name: the first DNS label of the endpoint host (`eocon-macbook-pro-…` from `wss://eocon-macbook-pro-….ts.net/v1/ws`), with hyphens kept. Truncate in the middle if long.
   - Login: fetch `GET https://<host>/v1/health` once after connecting (JSON `{"ok":true,"login":"…"}`) and store it in `AppModel` as `tailnetLogin: String?`. Show `<login> · Signed in with Tailscale`, or just `Signed in with Tailscale` while it's nil. On failure, stay nil. No retry loop.
   - `grep -rn "alex\|Alex\|Jordan\|Mac Studio" apple/ScriptCastRemote/Sources` must come back empty.
2. **Raw timestamps.** `EpisodeList.swift:156` prints `Edited 2026-11-15T22:39:45.358525Z`. Parse the ISO 8601 date (fractional seconds allowed) and show it relative: `Edited 2 min ago` / `Edited yesterday` / `Edited 12 Nov` (`RelativeDateTimeFormatter` under 7 days, otherwise `d MMM`). Fall back to hiding the line if parsing fails.
3. **Expanded player top.** The text "Collapse player" is drawn over the grabber at the top. Make it an icon-only (`chevron.down`) button, or hide it visually but keep it for VoiceOver (`.accessibilityLabel`), so the only visible thing at the top is the grabber.
4. **Expanded player lyrics.** The previous turn and next turns are not visible on the folded phone: the current turn fills the view. Use 28 pt for the current turn when the width is < 400, cap the current turn's own height (let it scroll inside the lyrics), and anchor the scroll so the previous turn's last line sits just above the current turn (`scrollTo(current, anchor: UnitPoint(x: 0, y: 0.2))`).
5. **Mini player title wraps.** `Emmanuel Theodore · Turn 000` wraps to two lines on the folded phone. Use `lineLimit(1)` with `.truncationMode(.middle)` on the speaker name, and keep `· Turn 000` intact (put them in an `HStack`, giving the turn index `layoutPriority(1)`).
6. **Turn text markup.** Turn text can contain HTML comments such as `<!-- SEG 01 · What it is -->`. Strip `<!-- … -->` (multi-line) and trim the result wherever turn text is displayed (rows, reading view, mini player, expanded player). Put the stripping in one helper (`Turn.displayText` or a function in `WordHighlighting.swift`) and add a unit test case for it in `WordHighlightingTests.swift`.

Acceptance: `** BUILD SUCCEEDED **`; tests compile; the grep in item 1 is empty. Report item → change.
