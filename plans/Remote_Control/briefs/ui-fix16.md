# UI fix round 16: iPad, collapsible Episodes column

Scope: **iPad only** (non-Duo branch). The Duo must not change. No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix16-build.log`. Screenshot: `ui-fix16-ipad-episodes.webp` (iPad landscape, the Episodes column circled).

- The Episodes column (title, Find an episode, Recent list) must be hideable. Use `NavigationSplitView` with a bound `columnVisibility`: hide the sidebar to show turns + detail only (`.doubleColumn`), and show it again for all three columns.
- Toggle button: a `sidebar.left` icon button at the **top left** of the header, before "scriptCast Remote". Use the system toggle if it renders in the header; otherwise add a custom button that animates `columnVisibility`.
- When collapsed, the turns column and the detail pane widen to use the space. The header and the bottom mini player stay as they are.
- Remember the choice across launches (`@AppStorage("ipadEpisodesHidden")`).
- iPad mini portrait already uses a two-column layout. Apply the same toggle there.
- Collapse the Episodes column automatically after an episode is picked: no. Leave it as the user set it.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass. Confirm that no Duo code path changed (list the files touched).
