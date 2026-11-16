# UI fix round 15: cover display rotated to landscape shows the old split layout

Same rules as before (Duo only, iPad unchanged, no git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix15-build.log`). Screenshot: `ui-fix15-cover-landscape.webp` (a frame from the operator's recording, rotated as recorded).

When the closed phone rotates and the system rotates the cover display to landscape, the app shows the old landscape split (turn list + selected turn + mini player), which is the non-Duo `flatLayout` branch for `size.width > size.height`. On the Duo cover display this layout must never appear.

- On the Duo, when the hinge is **closed** (or no division and not open) and the **window** is landscape (`size.width > size.height` from the scene geometry), show the tent viewer. Decide this from the window size, not only gravity. The window shape is what the system actually rotated.
- Route every Duo layout decision through `PostureContext`, so that no Duo path reaches `flatLayout`'s width-based landscape split. Grep for every `size.width > size.height` and `>= 500` / `>= 600` branch reachable on the Duo and gate them.
- Combine this with round 14's gravity debounce: the window-size rule wins immediately, and gravity only matters while the window is still portrait.
- Add a unit test: closed + landscape window size → tent; closed + portrait window → folded.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass. Report each Duo-reachable width branch you gated (file:line).
