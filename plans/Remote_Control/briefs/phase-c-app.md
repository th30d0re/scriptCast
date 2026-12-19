# Phase C app — confirm a job, watch it, restore a checkpoint

## PROHIBITIONS
- Do NOT run `git`. Edit only `apple/ScriptCastRemote/`. Do not edit `remote/` or `ui/`.
- Do not boot simulators. Rebuild and leave the log. No ATS keys. No device-model checks.
- The fixture test must keep decoding every file in `remote/protocol/fixtures/`, including the new Phase C files. Extend the decoder. Do not copy the fixtures.

## New messages
Same envelope. Add Codable bodies matching these files exactly:
`plan_job`, `job_plan`, `start_job`, `job_started`, `job_line`, `job_progress`, `job_exited`, `cancel_job`, `list_jobs`, `jobs`, `episode_changed`, `list_checkpoints`, `checkpoints`, `plan_restore`, `restore_plan`, `restore_checkpoint`.
`job_plan` body includes `plan_id`, `expires_in_s`, `command_line`, `synthesizes`, `overwrites`, `checkpoint_files`, `checkpoint_bytes`.
`error.code` may be `stale_plan` or `busy`.

## UI
From the turn table, a Jobs button opens a sheet:
- A preset menu with `turn-index`, `verify`, `repair`, and `precision-insert`. Send `plan_job` for the open episode.
- When `job_plan` arrives, show `ConfirmJob`: the command line, the overwrite list, and the checkpoint size. If `synthesizes` is true or `overwrites` is non-empty, the job starts only after a Confirm button. Otherwise send `start_job` immediately.
- `JobSheet` shows the live `job_line` text, the latest `job_progress` if one arrives, and a Cancel button that sends `cancel_job`.
- A Checkpoints button sends `list_checkpoints` and lists them. Restore sends `plan_restore`, shows the plan, and sends `restore_checkpoint` only after a second Confirm.
- Show `busy` and `stale_plan` in the existing error banner.

Keep the read-only episode and turn screens working. Rebuild with:

```sh
xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj -scheme ScriptCastRemote -destination 'generic/platform=iOS Simulator' -derivedDataPath apple/ScriptCastRemote/DerivedData CODE_SIGNING_ALLOWED=NO build > apple/ScriptCastRemote/logs/phase-c-build.log 2>&1
```

Put the `** BUILD **` line in NOTES.md.
