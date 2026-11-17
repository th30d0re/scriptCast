# UI fix round 20: iPad, remove the redundant Choose episode button

iPad only, Duo unchanged; no git; no simctl; log `apple/ScriptCastRemote/logs/ui-fix20-build.log`. Screenshot: `ui-fix20-ipad-header.webp` (the crossed-out button).

- Remove the "Choose episode" (`list.bullet`) button from the iPad header actions (`EpisodeHeaderActions` / `browseEpisodes` in the iPad header). The `sidebar.left` toggle at the top left (round 16) covers it.
- If the episode-browser sheet is then unused on iPad, leave the sheet code in place, but make sure nothing on iPad references the removed button.
- Do not touch the Duo's `list.bullet` toolbar button.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, and the files touched are listed.

## 2. iPad detail pane: Jobs card spacing (screenshots `ui-fix20-ipad-jobs-a.webp`, `ui-fix20-ipad-jobs-b.webp`)
The Jobs card ("Jobs · Plan before you render · Open") is pinned to the bottom of the detail pane with a large empty gap above it. When the pane scrolls, the card ends up hidden under the floating glass player.
- Remove the spacer or bottom pinning. Place the Jobs card directly after the Audio source block, with normal section spacing (about 24 pt).
- Make sure the detail scroll view uses the same `scrollBottomClearance` content margin as the other columns (round 18), so the Jobs card can always scroll fully clear of the player.
