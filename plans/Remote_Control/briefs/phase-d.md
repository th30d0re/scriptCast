# Phase D — edit a turn from the app

## PROHIBITIONS
- Do NOT run `git`. Do not edit `plans/` or Python.
- No real synthesis. Do not bind port 8790.
- Cargo and xcodebuild logs go under `remote/logs/` and `apple/ScriptCastRemote/logs/`. Finish them before reporting.
- `remote/src/` still does not spawn tools except through `scriptcast_ui` functions that already do.

## Server
Add protocol messages and golden fixtures:
- `get_turn_text` body `{episode_id, index}`
- `turn_text` body `{episode_id, index, body, script_sha256}`
- `edit_turn` body `{episode_id, index, new_body, script_sha256}`
- `edit_result` body `{episode_id, index, script_sha256}`
- error code `stale_script`

`get_turn_text` and `edit_turn` hold `episode_lock::try_lock` and return `busy` if it is taken.

Implement `remote/src/edit.rs`. Load the turn with `scriptcast_ui::script::load_turns`. That needs an `ExportCommand` from `scriptcast_ui::cli`, the same way the desktop does. If you cannot resolve `scriptcast-export` in a test, do not fake a successful save. The test for the save path builds a temporary script file and calls `script::splice` and `script::save` directly:
- a stale `script_sha256` is refused and the file bytes do not change
- a body that drops a `[clip:...]` tag is refused (`script::preserve_clip_tag`)
- a successful save's bytes equal `script::splice` for the same turn and body

`edit_turn` on the server calls `script::save` after the lock and the hash check. A mismatched hash is `stale_script` and writes nothing.

## App
In the selected turn view, an Edit button loads `get_turn_text` into a text field. Save sends `edit_turn`. On `edit_result`, show the turn as edited locally and offer "Re-render edited turns", which sends the existing `plan_job` with preset `precision-insert` and then the existing confirm sheet. Do not start that job without Confirm.

Extend `ProtocolFixtureTests` so every fixture file, including the new ones, still decodes.

## Checks
`cargo test --manifest-path remote/Cargo.toml --test phase_a --test phase_c` still passes, plus the new edit test. Rebuild the app with the same `xcodebuild` generic simulator command as Phase C. Record the results in `remote/NOTES.md`.
