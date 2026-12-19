# Phase E — reconnect, background audio, launchd agent

## PROHIBITIONS
- Do NOT run `git`. Do not edit `plans/` or Python. Do not run `launchctl` or `tailscale`. Do not bind port 8790.
- No real synthesis.
- Finish cargo and xcodebuild before reporting. Logs under `remote/logs/` and `apple/ScriptCastRemote/logs/`.

## Server replay
Keep a ring of the last `ring_events` server events (`job_line`, `job_progress`, `job_exited`, `episode_changed`), each with a monotonic `seq`.

Add fixtures and messages:
- `resume` body `{session_id, last_seq}`
- `replay_gap` body `{snapshot: {jobs, episodes}}`

After `hello`/`welcome`, a `resume` replies with every buffered event whose `seq` is greater than `last_seq`, in order, once each. If `last_seq` is older than the oldest buffered seq and the ring has dropped events, send one `replay_gap` and do not replay a partial gap. A `session_id` from before this process started gets `replay_gap` too.

`remote/tests/phase_e.rs`:
1. Start a fixture job, record events, disconnect, reconnect, `resume` from the last seq seen. The new socket gets only newer events, with no duplicate and no hole.
2. Set `ring_events` to 50, generate more than 50 events, resume from seq 1, and assert the reply is `replay_gap` rather than a partial replay.
3. Drop the server task, start a new one, resume with the old `session_id`, and assert `replay_gap`.

`cargo test --manifest-path remote/Cargo.toml --test phase_a --test phase_c --test phase_d --test phase_e` is the bar. The sandbox may deny `127.0.0.1:0`. Still write the tests so they bind that address. Do not skip them.

## App
In `RemoteClient`, when the socket drops, reconnect with backoff starting at 1 second, doubling to 30 seconds, with jitter. Send a WebSocket ping every 15 seconds while connected. On reconnect, send `resume` with the last `seq` you observed. A `replay_gap` refreshes the episode list and the job list.

Info.plist: `UIBackgroundModes` = `audio` only. While audio is playing, set `MPNowPlayingInfoCenter` title to the turn text and speaker. Do not add other background modes.

Show four distinct connection messages, not one generic error:
- URL cannot be parsed or the name does not resolve: "Mac unreachable"
- HTTP 403 on the upgrade: "Not your tailnet login"
- `incompatible`: keep the existing update message
- any other drop: "Reconnecting"

## launchd
Add `remote/launchd/com.scriptcast.remote.plist`, a user agent with `KeepAlive` true, `StandardOutPath` and `StandardErrorPath` `~/Library/Logs/scriptCast/remote.log`, and `ProgramArguments` of `/usr/local/bin/scriptcast-remote` and `serve`. Do not load it.

Rebuild the app for the generic simulator. Note the `** BUILD **` line and that the agent was not loaded.
