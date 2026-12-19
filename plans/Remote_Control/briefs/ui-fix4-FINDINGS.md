# UI fix round 4 — FINDINGS

Build: `** BUILD SUCCEEDED **` in `apple/ScriptCastRemote/logs/ui-fix4-build.log`.
Acceptance greps: `Slider(` in ExpandedPlayer empty; no `sin(`/`random`/`seed` bar heights in WaveformBars / ExpandedPlayer.

## Item → change

### 1. Actions in system bar / trailing items (not header capsule)
- **Duo flat:** `duoFlatLayout` — outer `NavigationStack` with `EpisodeActionsToolbar` (`.primaryAction`) + `DuoStatusBar` (Connected + Mac name only). No action icons in a capsule.
- **Duo hinged / folded:** `EpisodeActionsToolbar` + `DuoPlaybackToolbar` on the stacks that already host chrome; Settings added when `!usesSystemTabs`.
- **iPad:** `AppHeaderBar` capsule keeps Connected + Mac name only; `EpisodeHeaderActions` moved to trailing items beside the capsule (header bar trailing, not inside the glass capsule).
- Files: `ContentView.swift`, `EpisodeActionsMenu.swift`, `EpisodeList.swift`, `TurnTable.swift`.

### 2. Episode title as inline navigation title
- Duo flat / hinged: `.navigationTitle(episode.title)` + `.inline` on the outer chrome stack.
- `TurnTable` with `embedsInOuterNavigation` uses empty title so the large clipped under-header title is gone.
- Stray clipped left-edge letters were from the squeezed AppHeaderBar / large title; Duo no longer draws that large title under the header.
- Files: `ContentView.swift`, `TurnTable.swift`.

### 3. Turn filter bar wrap
- Removed `Episodes` button from the filter bar (episode choice stays a toolbar action).
- Speaker picker: `.lineLimit(1)` + `.fixedSize()`.
- Search fills remaining width; under ~280 pt available width collapses to a magnifying-glass button that expands.
- Files: `TurnTable.swift`.

### 4. Detail reading font
- `SelectedTurn` uses pane width: 22 pt if `< 500`, else 26; `lineSpacing: 6`.
- Expanded player keeps larger OpenDyslexic sizes.
- Files: `TurnTable.swift` (`SelectedTurn`), `ReadingView.swift` (`lineSpacing` param).

### 5. Mini player transport → Duo system bar; full width
- `DuoPlaybackToolbar`: play/pause + skip-forward-15 as `ToolbarItemGroup(placement: .bottomBar)`.
- Gated with `DeviceKind.isDuo` (phone idiom / DEBUG posture override).
- Mini player on Duo: no in-bar transport; shorter (`minHeight` 72); horizontal padding 0 so glass reaches content trailing edge.
- iPad: transport stays in the mini player.
- **Placement note:** used `.bottomBar` so items sit at the bottom of the system chrome (next to tabs on the folded cover). On a physical Duo, if `.bottomBar` does not land in the vertical rail, try `.primaryAction` — not verified on device (no simctl per brief).
- Files: `EpisodeActionsMenu.swift`, `MiniPlayer.swift`, `ContentView.swift`, `EpisodeList.swift`, `TurnTable.swift`.

### 6. Expanded player: real waveform scrubber; landscape transport right
- Removed `Slider` and fake `MirroredWaveform` (`sin` heights).
- Added `TurnWaveform.swift`: download WAV via `model.client.audioURL` + `URLSession` to Caches, `AVAudioFile` → N peaks (max abs per bucket), memory cache by turn id, flat placeholder until ready.
- `WaveformScrubber`: tap/drag seek; accent played / dimmed remainder; times under it.
- `WaveformBars` uses the same peaks (no generative bars).
- Landscape (`width > height`): transport row to the right of the waveform; portrait: centred under.
- `project.pbxproj` includes `TurnWaveform.swift`.
- Files: `TurnWaveform.swift`, `ExpandedPlayer.swift`, `WaveformBars.swift`, `LaptopDeck.swift` (WaveformBars call site), `project.pbxproj`.

## Could not place / caveats
- Duo vertical-rail landing for `.bottomBar` transport was not verified on hardware (brief forbids simctl).
- WAV cache is keyed by turn id only; a re-render that reuses the same id may show stale peaks until cache is cleared.
- iPad trailing actions are header-bar trailing views (`EpisodeHeaderActions`), not a `NavigationStack` toolbar, because the multi-column iPad layout still uses nested per-column stacks under `AppHeaderBar`.
