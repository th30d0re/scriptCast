# Phase A — scriptCast Remote read-only server

## PROHIBITIONS (read first)
- Do NOT run `git`. Do not commit. The orchestrator reviews and commits.
- Work only in this worktree. Do not edit Python. Do not edit `plans/`. Do not touch `remote/spike/` except the one headless list swap named below.
- No network. Crates are in `./.cargo-home`. Every cargo command uses `CARGO_HOME="$PWD/.cargo-home"` (this worktree, absolute) and `--offline`. If a crate is missing, STOP and name it. Do not vendor or download.
- Do not bind `127.0.0.1:8790`. A Phase 0 spike already listens there. Tests bind port 0.
- Do not run `tailscale`. Do not boot simulators.
- Redirect `cargo` output to `remote/logs/` and read only the tail. Run commands to completion before reporting.
- `remote/src/` must not call `std::process::Command` and must not name Python tools (`scriptcast`, `scriptcast-verify`, and the rest). Episode loading, turns, and verification come from the `scriptcast-ui` library.

## Decisions already made
- Standalone binary `scriptcast-remote`. `remote/` is already excluded from the root workspace. Keep that.
- Link `scriptcast-ui` by path. Versions in `remote/Cargo.toml` and `remote/Cargo.lock` are already resolved (axum 0.8.9 with `ws`, tokio 1.54, tower 0.5, tower-http 0.7.1 with `fs`, serde, serde_json, tokio-tungstenite 0.30, futures-util, sha2 0.11, toml). Keep them. You may add a feature flag those crates already have; do not bump versions.
- Transport is Tailscale Serve, not a mode in config. Bind `127.0.0.1` only. Identity is the `Tailscale-User-Login` header. Missing header or any other login is HTTP 403 before the WebSocket upgrade and on every HTTP route. Decode RFC 2047 `=?utf-8?q?...?=` (underscore is space). The Phase 0 decoder is in `remote/spike/transport/src/lib.rs` (`decode_login`); reimplement it in `remote/src/identity.rs`, do not depend on the spike crate.
- Audio auth is that header plus a per-session token in `?t=`. `AVURLAssetHTTPHeaderFieldsKey` is private, so the token is in the query.
- axum 0.8 routes are `/{param}`. `ServeFile` returns `Response<ServeFileSystemResponseBody>`; map it to `Response<Body>` (the spike hit E0308 on this).

## Wire contract
Envelope JSON: `{"type": string, "id": number or omitted, "seq": number or omitted, "body": object}`.
Client requests carry `id`. The direct reply echoes `id`. Server events carry `seq`. Protocol number is `1`.

Phase A messages (one golden file each under `remote/protocol/fixtures/`):
- `hello` body `{protocol, app_version, device}`
- `welcome` body `{protocol: 1, server_version, capabilities: ["read"], session_id, audio_token}`
- `incompatible` body `{min: 1, max: 1}`
- `list_episodes` body `{}`
- `episodes` body `{episodes: [{episode_id, title, turn_count, total_ms, rendered_at, verification: {passed, failed, not_verified, missing_audio}}]}`
- `open_episode` body `{episode_id}`
- `episode` body `{episode_id, title, turn_count, total_ms, speakers: [{id, name}]}`
- `turns` body `{episode_id, offset, limit}`
- `turn_page` body `{episode_id, offset, turns: [{index, id, speaker, start_ms, end_ms, text, verification}]}`
- `error` body `{code, message}` with code one of `not_found`, `forbidden`, `incompatible`, `invalid`, `internal`

`verification` on a turn is `passed`, `failed`, `not_verified`, or `missing_audio`, from `scriptcast_ui::episode::VerificationState`. Do not send filesystem paths. `title` is `Episode.manifest.episode_id`. `text` is `Turn.first_words`. `speaker` is the speaker display name.

## Tasks

0. One shared command list, so the remote cannot drift later. In `ui/src/cli.rs`, next to `required_flags`, add `pub const COMMAND_NAMES: &[&str]` with exactly the names in `App::refresh_commands` (`ui/src/jobs.rs`, the array starting at the `"scriptcast"` literal). Make `refresh_commands` iterate `COMMAND_NAMES`. Make `remote/spike/headless/src/main.rs` use `COMMAND_NAMES` instead of its own array. No behavior change. Do not start jobs from `remote/src/`.

1. `remote/src/protocol.rs`: serde types for the envelope and the messages above. A unit test reads every file in `remote/protocol/fixtures/` and round-trips it through the envelope.

2. `remote/src/config.rs` and `remote.example.toml`. Fields: `port` (u16), `owner_login` (string, required), `project_roots` (array of strings, required, non-empty), `ring_events` (u64, default 5000). Expand a leading `~`. Missing owner or roots is an error that names the field. Default config path is `~/Library/Application Support/scriptCast/remote.toml`, overridable with `--config`. Do not create that file.

3. `remote/src/registry.rs`. For each configured root, find the project with `scriptcast_ui::episode::find_project_root` (a directory containing `scriptcast.toml`; if the root itself has one, that is the project). Walk that project for directories containing `episode_manifest.json`. Do not follow symlinks that resolve outside the project root: if the canonical path is not under the canonical project root, skip it. Load with `Episode::load`. Skip a directory that fails to load and count it; do not abort the registry. `episode_id` is the first 16 hex chars of SHA-256 of the canonical episode directory. Rebuild on `list_episodes`. Unknown id, a path, `../../etc`, or a percent-encoded path is `not_found` and must not touch the filesystem outside the roots.

4. `remote/src/identity.rs`. Header check as above. Unit tests: missing, wrong login, exact owner, RFC 2047 owner.

5. `remote/src/http.rs`. Routes:
   - `GET /v1/health` → `{"ok": true, "login": "<decoded login>"}` after the gate.
   - `GET /v1/ws` → upgrade only after the gate.
   - `GET /v1/episodes/{episode_id}/turns/{index}/audio?t=` → the processed WAV from `Turn.wav_paths` for that turn index, via `tower_http::services::ServeFile`. 206 on Range, `Accept-Ranges: bytes`, `Content-Range`, `Content-Type: audio/wav`. 403 on a bad or missing token even when the login is the owner. 404 when the turn or file is absent.
   - `GET /v1/episodes/{episode_id}/stills/{name}` → only a file whose name is a single path component (no `/`, no `..`) inside `episode_dir/stills`. Anything else is 404. Same token rule.

6. `remote/src/session.rs`. On `hello` with `protocol == 1`, reply `welcome` and remember `session_id` and `audio_token`. Any other protocol gets `incompatible` and no token. `list_episodes`, `open_episode`, and `turns` behave as the contract. `open_episode` for an unknown id is `error` `not_found`. `turns` limit defaults to 50 and caps at 200. Logs go to stderr only. A log line must not be written as a WebSocket frame.

7. `remote/src/main.rs`. Subcommands: `serve`, `check`, `print-config`. `serve` binds `127.0.0.1:port` from config and refuses any other address. `check` prints the bind address, `identity=tailscale-user-login`, each root, how many episodes loaded, and how many directories were skipped. `print-config` prints the resolved config with secrets intact (the owner login is not a secret) and exits.

8. `remote/tests/phase_a.rs` starts the server on `127.0.0.1:0` against `ui/tests/fixtures` (it has `scriptcast.toml` and `episode_small/` with `episode_manifest.json` and `Samples/Processed/turn_1_0.wav`). Assert, as real tests, not comments:
   (a) WebSocket upgrade with no `Tailscale-User-Login`, and with a different login, is rejected (HTTP 403) and no welcome is sent.
   (b) `hello` with `protocol: 2` returns `incompatible`.
   (c) `hello` with `protocol: 1` then `list_episodes` returns the fixture episode, and `open_episode` plus `turns` returns turn index 1.
   (d) `open_episode` with `../../etc` and with a percent-encoded `..` id returns `not_found`.
   (e) `Range: bytes=0-99` on turn 1's audio with the session token returns 206 and those 100 bytes of `turn_1_0.wav`. A wrong token returns 403.
   (f) `stills/../../secret` and `stills/%2E%2E` return 404.

## Acceptance
`cargo test --offline` in `remote/` is green, including the fixture round-trip and phase_a (a)–(f). `cargo test --offline -p scriptcast-ui --lib` still builds. Write `remote/NOTES.md` with the command tails. Do not start Phase B.
