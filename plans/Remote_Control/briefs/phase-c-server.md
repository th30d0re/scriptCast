# Phase C server — job control

## PROHIBITIONS
- Do NOT run `git`. Do not commit. Do not edit `plans/` or `apple/`.
- No network. `CARGO_HOME` may be the default user cache. You may `cargo fetch` only if a crate is missing from the lock you are allowed to add (`fd-lock` 4). Do not bump other versions.
- Do not run a real synthesis tool. Tests use a local fixture program.
- `remote/src/` still must not name Python tools and must not call `std::process::Command` itself. Spawning goes through `scriptcast_ui::runner::Job::start`.
- Redirect cargo output to `remote/logs/` and finish the run before reporting.
- Do not bind port 8790.

## Add
Protocol messages, with one golden file each in `remote/protocol/fixtures/` (same envelope as Phase A):
- `plan_job` body `{episode_id, preset, turns: [number]}`. `turns` may be empty.
- `job_plan` body `{plan_id, expires_in_s: 120, command_line, synthesizes, overwrites: [string], checkpoint_files, checkpoint_bytes}`
- `start_job` body `{plan_id}`
- `job_started` body `{job_id, episode_id, preset}`
- `job_line` body `{job_id, stream: "stdout"|"stderr", text}` and it carries `seq`
- `job_progress` body `{job_id, event}` where event is the parsed progress JSON object, or omit this message if the fixture tool prints no progress file
- `job_exited` body `{job_id, code, canceled: bool}`
- `cancel_job` body `{job_id}`
- `list_jobs` body `{}` and reply `jobs` body `{jobs: [{job_id, episode_id, preset, state}]}`
- `episode_changed` body `{episode_id}`
- `list_checkpoints` body `{episode_id}` and reply `checkpoints`
- `plan_restore` body `{episode_id, checkpoint_id}` and reply `restore_plan` `{plan_id}`
- `restore_checkpoint` body `{plan_id}`

`error.code` gains `stale_plan` and `busy`. A `start_job` with no plan, an unknown plan, or a plan older than 120 seconds is `stale_plan`.

## Behavior
`plan_job` uses `scriptcast_ui::runner::JobSpec::from_preset` and `checkpoint::plan_files`. The plan binds the preset, the turns, and a state hash of `episode_manifest.json`, `render_state.json`, the script file, and `stress.json` (size, mtime, and SHA-256 of the manifest and the script only). `command_line` is the spec's display string. `synthesizes` is the spec's flag. Overwrites come from the checkpoint plan. Nothing runs.

`start_job` recomputes the hash. On mismatch, `stale_plan`. Otherwise take an exclusive `flock` on `<episode>/.scriptcast.lock` via the `fd-lock` crate. If the lock is already held, reply `busy` and do not start. Then `checkpoint::create` if the spec synthesizes or overwrites, then `Job::start` with a no-op waker. Emit `job_started` only after the checkpoint returns. Forward stdout and stderr as `job_line` with an increasing `seq`. On exit, release the lock, reload the episode, and send `job_exited` then `episode_changed`.

`cancel_job` calls `Job::cancel`. The exit is `canceled: true`.

`plan_restore` then `restore_checkpoint` calls `checkpoint::restore` while holding the same lock. A second job or restore on a locked episode is `busy`.

Put the lock helper in `ui/src/episode_lock.rs` and export it from `ui/src/lib.rs`. `try_lock(dir) -> Result<Guard, String>`. The error string contains `busy`.

Desktop: in `ui/src/phase_j.rs` `launch_durable`, try the lock before `detached::launch`. On failure, set the existing job error path with that message and do not launch. Hold the guard in the job state until `poll_jobs` observes a terminal state, then drop it. Do not otherwise change desktop behavior.

## Tests
`remote/tests/phase_c.rs`, one server on `127.0.0.1:0`, owner header as in `phase_a.rs`. Fixture program: `remote/tests/fixtures/bin/slow-tool`, a shell script that prints `started`, sleeps, and exits 0 on SIGTERM. For these tests, resolve the preset `turn-index` to that program by a test-only override on the server (a function under `#[cfg(test)]` or an argument on the test harness). Do not invoke the real `scriptcast-turn-index`.

Assert:
(a) `start_job` without a plan is `stale_plan` and starts nothing.
(b) a plan whose episode file changes before `start_job` is `stale_plan`.
(c) when the spec synthesizes or overwrites, the checkpoint directory exists before the fixture program prints `started`. Use a preset that plans files, or set the test spec's overwrite list so `checkpoint::create` runs. Order must be visible in the event log.
(d) a second `start_job` while the first holds the lock is `busy`.
(e) `cancel_job` yields `job_exited` with `canceled: true`.
(f) a second websocket that connects after `job_started` and sends `list_jobs` sees the running job, and receives later `job_line` events.

`cargo test --manifest-path remote/Cargo.toml --test phase_c --test phase_a` must pass. Write the tails in `remote/NOTES.md`. Do not start the app work.
