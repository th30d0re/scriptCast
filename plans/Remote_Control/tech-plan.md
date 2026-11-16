# Tech Plan: scriptCast Remote

Source plan: [plan.md](plan.md)
Research brief: [research/brief.md](research/brief.md) → findings in `research/findings.md`

---

## Architectural Approach

Two nodes and one boundary, with the existing desktop app as a peer on the Mac:

- **Control boundary (WebSocket + HTTP over Tailscale, JSON v1):** the iPad / iPhone Duo app talks to `scriptcast-remote` only through a versioned JSON protocol and HTTP range downloads. The app holds no paths, no command lines it builds itself, and no knowledge of the Python tools. It renders what the server sends and returns user intent (ids, preset names, turn indices, edited text).
- **Library boundary (in-process Rust):** `scriptcast-remote` contains no scriptCast logic of its own. Episode loading, presets, checkpoints, script edits, progress parsing and PATH resolution are calls into the `scriptcast-ui` library, so the desktop and the remote cannot drift.
- **Process boundary (unchanged):** the Python tools run exactly as the desktop runs them: same program resolution, same args, same environment, same progress JSONL.

Guiding rule: the server is the only authority. It validates every request against its own registry and state, plans before it acts, checkpoints before it overwrites, and keeps running jobs when clients go away. The client is replaceable — a Rust test client stands in for it in every server phase.

## Key Architectural Decisions

| # | Decision | Choice | Rationale | Status |
|---|---|---|---|---|
| D1 | Server shape | Standalone daemon `scriptcast-remote` (launchd user agent), not embedded in the desktop window | Works with the window closed; a desktop crash or quit does not kill remote jobs; one process owns the network surface | proposed — G0 |
| D2 | Reuse | Link `scriptcast-ui` as a path dependency; Phase 0 refactor removes `egui::Context` from `Job::start` | Zero drift with desktop presets and checkpoints; the refactor is one parameter (`runner.rs:488`, `:567`) | proposed — confirm build cost in Phase 0; extract `scriptcast-core` only if needed |
| D3 | Transport + identity | Default: bind `127.0.0.1`, publish with `tailscale serve` (HTTPS, valid tailnet cert, identity headers). Fallback: bind the 100.x address and resolve identity with LocalAPI `whois` | HTTPS satisfies ATS without exceptions; identity arrives per request. Flipper used raw 100.x for a WS client in a BLE bridge; here a TLS name is worth the DNS dependency | **resolved — Serve** (findings Q1-Q3; see Resolved Research Facts); operator confirms at G0 |
| D4 | Authorization | Tailnet ACL + owner-login check on every request; no app-level passwords | Tailscale already authenticates devices; the owner check stops a shared-in node or another tailnet user | proposed |
| D5 | Protocol | One WebSocket `/v1/ws`, envelope `{type, id?, seq?, body}`, `protocol: 1`; requests carry `id`, server events carry `seq` | Simple to replay, easy to fixture, one socket to keep alive | proposed |
| D6 | Binary data | HTTP `GET` with Range for audio and stills, not over the socket | AVPlayer streams natively; seeking works; the socket stays small | proposed — `[CONFIRM Q4]` |
| D7 | Paths | Opaque `episode_id` from a server-side registry over configured roots; the client never sends a path | Removes traversal and "open any file" from the threat model | fixed |
| D8 | State-changing jobs | Plan-then-confirm: `plan_job` → `job_plan{plan_id}` → `start_job{plan_id}`; plan bound to an episode state hash, 120 s expiry; checkpoint before spawn | Mirrors the desktop confirmation dialog; a stale or replayed confirm cannot run | fixed |
| D9 | Concurrency with desktop | Shared `flock` on `<episode>/.scriptcast.lock` taken by both apps around jobs and edits | Prevents two renders racing on one episode; clear "busy" message on either side | proposed — desktop change, operator review |
| D10 | Swift contract | Hand-written Codable mirror + shared golden fixtures decoded by both Rust and Swift tests | No codegen toolchain; drift fails a test on either side | proposed |
| D11 | Layout targets | iPad and iPhone Duo first (`NavigationSplitView`, 3 / 2 / 1 columns by width); compact iPhone in Phase F | Operator priority; build with current SDK so the Duo is not treated as an iPad | proposed — `[CONFIRM Q5/Q6]` |
| D12 | Audio location | Audio plays on the device, never on the Mac | The point of the remote is to review away from the Mac | fixed |

## Architecture Validation Notes

- **Library reuse is the drift guard (D2).** If the remote ever builds a command line itself, presets will drift from the desktop. Review rule: `remote/src/` contains no `Command::new` and no Python tool names except in tests.
- **Plan binding (D8).** The state hash must cover every file a preset reads to decide what to do: `episode_manifest.json`, `render_state.json`, the script file, `stress.json`. Use size + mtime + a SHA-256 of the manifest and script; the WAVs are not hashed.
- **Identity per request, not per connection only (D4).** The audio endpoint is a separate HTTP request; it is gated too. With Serve, the header is on every request; with direct bind, cache `whois` per peer address for a short TTL.
- **Event ordering (D5).** `seq` is per server session, monotonic, assigned at fan-out. Replay sends events with `seq > last_seq` in order. A job line is never sent twice to the same session.

## Failure Modes

| Failure | Detection | Handling |
|---|---|---|
| Non-owner device on the tailnet connects | identity gate | 403 before upgrade; logged with peer node and login |
| Client sends a path or unknown id | registry lookup | `not_found`; no filesystem access |
| Stale confirm (episode changed since plan) | state hash mismatch at `start_job` | `stale_plan`; client re-plans and re-shows the confirm |
| Desktop and remote start jobs on one episode | `.scriptcast.lock` held | `busy{holder}`; desktop shows the same message |
| Client disconnects mid-job | socket close | job continues; events buffered; replay on resume |
| Ring buffer overflow during a long disconnect | `last_seq` older than the ring | `replay_gap` + fresh snapshot (job state, last 200 lines) |
| Tailscale down on the Mac at boot | bind fails / `EADDRNOTAVAIL` / Serve not configured | retry with backoff; `check` reports it; launchd keeps the agent alive |
| launchd minimal PATH hides `uv`/Python | tool resolution fails | use `cli::login_path` like the desktop does; `check` prints the resolved tools |
| Idle TCP black-holed over cellular | missed pongs | 15 s ping, 2 misses → reconnect |
| App backgrounded | scene phase | audio continues (background mode); socket allowed to drop; resume on foreground |
| Protocol version skew | `hello` | `incompatible{min,max}` → "update the app" / "update the Mac" |
| Edit against a changed script | `script_hash` mismatch | `stale_script`; app reloads the turn text |
| Clip tag removed by an edit | `script::preserve_clip_tag` error | `edit_rejected` with the reason |
| Mac asleep | connection timeout | "Mac unreachable"; no wake-on-LAN in scope |

## Data Model

### Wire envelope (JSON, protocol 1)

```json
{ "type": "job_line", "seq": 1842, "body": { "job_id": "j-7", "stream": "stderr", "text": "turn 212 verified" } }
{ "type": "plan_job", "id": 31, "body": { "episode_id": "e-3f9c…", "preset": "regenerate_turns", "turns": [212, 213] } }
{ "type": "job_plan", "id": 31, "body": { "plan_id": "p-…", "expires_in_s": 120, "command_line": "…", "synthesizes": true,
  "overwrites": ["Samples/Processed/…"], "checkpoint_files": 14, "checkpoint_bytes": 18350080 } }
```

- Requests from the client carry `id`; the server's direct answer echoes the `id`. Server events carry `seq`.
- `error{code, message}` codes: `not_found`, `forbidden`, `incompatible`, `stale_plan`, `stale_script`, `busy`, `invalid`, `internal`.
- Preset names are the desktop `Preset::name()` strings (`runner.rs:44-62`), so the vocabulary is shared.

### Server state

- `Registry`: `episode_id -> canonical dir` over configured roots; rebuilt on start and on `list_episodes`.
- `Plan`: `plan_id -> {episode_id, preset, turns, state_hash, created_at}`; 120 s TTL.
- `JobRecord`: `job_id -> {episode_id, preset, started_at, state, exit_code, progress, last_lines ring}`.
- `Session`: `session_id -> {identity, last_seq_sent, subscriptions}`; event ring shared, 5 000 events default.

### Config (`~/Library/Application Support/scriptCast/remote.toml`)

```toml
port = 8790                  # loopback port; always 127.0.0.1, published by `tailscale serve`
owner_login = "user@example.com"   # the operator's Tailscale login; required
project_roots = ["~/Documents/Theory/TheOriginalPower"]
ring_events = 5000
```

## Component Architecture

### `scriptcast-remote` (Mac)

- **config / main:** load and validate config; `serve`, `check`, `print-config`.
- **identity:** Serve header or `whois` check; owner match.
- **registry:** project discovery via `episode::find_project_root`; ids; path canonicalization.
- **http (axum):** `/v1/health`, `/v1/ws`, audio and still routes with Range.
- **session:** handshake, request dispatch, event subscription, replay.
- **jobs:** plan/confirm, state hash, lock, checkpoint, `Job::start`, fan-out, cancel, restore.
- **edit (Phase D):** script load, hash check, save.

### `ScriptCastRemote` (iPadOS / iPhone Duo)

- **Protocol:** Codable messages.
- **RemoteClient:** one actor owning the socket, request map, event stream, resume, ping.
- **TurnPlayer:** AVPlayer, Now Playing, remote commands.
- **Views:** EpisodeList, TurnTable, SelectedTurn, ConfirmJob, JobSheet, Checkpoints, Settings.

## Component Boundaries

- The app imports nothing from scriptCast; its only contract is `remote/protocol/fixtures/` plus the HTTP routes.
- `remote/` depends on `scriptcast-ui` (lib) and must not depend on `eframe` APIs beyond what the lib already links.
- The desktop app gains exactly two changes: the waker parameter (Phase 0) and the shared lock (Phase C).

## Integration Sequence

```mermaid
flowchart TD
    p0["Phase 0: waker refactor + transport spike"] --> pa["Phase A: read-only server + Rust test client"]
    pa --> pb["Phase B: read-only app (iPad + Duo)"]
    pa --> pc["Phase C: job control + shared lock"]
    pb --> pc
    pc --> pd["Phase D: editing"]
    pc --> pe["Phase E: hardening"]
    pd --> pe
    pe --> pf["Phase F: compact iPhone (gated)"]
```

## Resolved Research Facts

From `research/findings.md` (agy `gemini-3.8-flash-high`, 2026-11-15; 75 facts tagged VERIFIED, none UNVERIFIED). Tailscale source refs are tag `v1.104.7`. Reviewed by Claude: Q5/Q6 screen facts cross-checked against the local `iPhone Duo` simulator profile; items marked ⚠ are doubtful or unchecked and must be confirmed in Phase 0 before code depends on them.

| Q | Fact | Value used | Source | Status |
|---|---|---|---|---|
| Q1 | Serve identity headers | `Tailscale-User-Login` (RFC 2047 Q-encoded if non-ASCII), `Tailscale-User-Name`, `X-Forwarded-For` = peer 100.x. Set on every request **including the WS upgrade**. Client-supplied variants are stripped. No node-name header. **Tagged nodes get no user headers** → the gate must reject a request with no `Tailscale-User-Login`. Backend MUST bind `127.0.0.1` only | `ipn/ipnlocal/serve.go` L1010-1015, L1159-1224 | ✅ |
| Q1 | Serve command | `tailscale serve --bg --https=443 http://127.0.0.1:8790`; `--bg` persists across reboot and `tailscale down/up` | tailscale-cli/serve docs | ✅ |
| Q2 | Serve vs direct | Serve: agent just listens on loopback, no Tailscale startup race. Direct bind: `EADDRNOTAVAIL` (errno 49) until utun is up; `whois` via LocalAPI is sub-ms, via CLI ~10-50 ms. Tailscale recommends Serve | `ipn/ipnlocal/local.go` L1795-1825; Serve docs | ✅ |
| Q2 | macOS LocalAPI path | No `/var/run/tailscaled.socket` on either GUI variant; App Store = sandboxed dynamic port + token found via `lsof`; standalone = `/Library/Tailscale/ipnport` + `sameuserproof-<port>`. CLI at `/Applications/Tailscale.app/Contents/MacOS/Tailscale` | `safesocket/safesocket_darwin.go` | ✅ (only matters for the direct fallback) |
| Q3 | ATS | `https`/`wss` to `*.ts.net` (Let's Encrypt) needs **no ATS keys**. Plain `ws`/`http` to 100.x is blocked by default; CGNAT is not reliably "local networking" | Apple ATS docs | ✅ — ⚠ the findings' `100.64.0.0/10` CIDR under `NSExceptionDomains` looks wrong (that key takes domain names); moot under Serve |
| Q4 | AVPlayer + Range | Server must answer 206 with `Accept-Ranges: bytes`, `Content-Range`, partial `Content-Length`, `Content-Type: audio/wav`; a 200 makes the asset unseekable. `tower-http` 0.7.1 `ServeFile` implements RFC 9110 ranges incl. `If-Range` | Apple AVURLAsset; RFC 9110 §14; tower-http changelog | ✅ |
| Q4 | Audio auth | `AVURLAssetHTTPHeaderFieldsKey` is still **private** → use a short-lived signed token in the query (`?t=`). With Serve the identity header also arrives on audio requests, so the token is defence in depth | Apple AVURLAsset docs | ✅ |
| Q5 | Duo SDK | Build with the iOS 27 SDK (Xcode 27.1+; this Mac has Xcode 27.2 / iOS 27.2 SDK); UIScene lifecycle with `UIApplicationSceneManifest` (SwiftUI `App` does this); valid launch screen (TN3208); no idiom checks, no `UIScreen.main`. `UIRequiresFullScreen` is ignored (TN3192) | TN3192, TN3208, "Three steps to make your app shine on iPhone Duo" | ✅ — ⚠ citation URLs not opened by Claude |
| Q6 | Duo layout | Folded 466×678 pt (1398×2034 px @3x, 460 ppi) — compact width; unfolded 626×890 pt — regular width both orientations. `NavigationSplitView` collapses to a stack when compact, 2-3 columns when regular. Fold changes: SwiftUI `onHingeChange`; avoid the `.division` region | HIG layout / devices; local simulator `capabilities.plist` (folded size confirmed) | ✅ folded size confirmed locally; ⚠ unfolded size, `onHingeChange` name to confirm in the SDK headers in Phase 0 |
| Q7 | Background | With `UIBackgroundModes: audio` and active `.playback` the process stays alive and sockets stay open; without playback suspension in ~5 s (≤30 s with `beginBackgroundTask`). `MPNowPlayingInfoCenter` + `MPRemoteCommandCenter` expected | Apple background execution docs | ✅ |
| Q8 | WS client | `URLSessionWebSocketTask` does not survive Wi-Fi↔cellular switches; `NWProtocolWebSocket` (Network.framework) has auto-reply ping, viability and path-migration handlers → use **NWConnection + NWProtocolWebSocket**. Keepalive ping 15-25 s (WireGuard keepalive 25 s; NAT/DERP idle drops at 30-60 s) → keep the plan's 15 s | Apple Network.framework docs; WireGuard | ✅ |
| Q9 | Crates | `axum` 0.8.9 (built-in WS, `Message` uses `Bytes`/`Utf8Bytes`, routes `/{param}`), `tokio` 1.54.1, `tokio-tungstenite` 0.30.0 (test client), `tower-http` 0.7.1, `serde` 1.0.229 | crates.io / changelogs | ✅ |
| Q10 | flock | Advisory, per open file description, released on exit or crash. Works between two processes on one Mac; not across devices via iCloud Drive. Crate: `fd-lock` 4.0.4 (RAII) | flock(2); fd-lock docs | ✅ |

**Decision D3 resolved → Tailscale Serve.** Loopback bind on `127.0.0.1:8790`, published with `tailscale serve --bg --https=443 http://127.0.0.1:8790`, identity from `Tailscale-User-Login` (missing header → 403), `wss://<mac>.<tailnet>.ts.net/v1/ws`, no ATS exceptions. Direct 100.x bind is dropped as a mode; `config.transport` is removed. Pending operator confirmation at G0.
