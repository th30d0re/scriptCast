# UI fix round 12

Same rules as before (Duo only, iPad unchanged, no git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix12-build.log`).

1. **Remove the Reload episode button** (`arrow.clockwise`) from the Duo toolbar group and the Duo tent toolbar. The iPad header keeps its own.
2. **Pull to refresh the turn list:** add `.refreshable { await model.reloadCurrentEpisode() }` to the turn list on the Duo, in every layout that shows it (folded list, unfolded portrait, unfolded landscape, book). The episode list gets `.refreshable` too, reloading the episode list.
3. If round 11's status-dot fix did not land the dot inside the right-hand system bar's group, say so plainly.

Acceptance:
- `** BUILD SUCCEEDED **`, posture tests pass.
- `grep -n "arrow.clockwise" Sources` shows it only in iPad-only code.
