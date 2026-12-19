# Plan: scriptCast Remote — Rust Server over Tailscale + Swift App for iPad and iPhone Duo

Host project: `file:Dev/Tools/scriptCast/` (branch `dev`). New crate `remote/` (Rust, binary `scriptcast-remote`); new app `apple/ScriptCastRemote/` (SwiftUI, iPadOS + iPhone Duo).
Precedent: `file:Dev/Tools/flipperMCP/plans/plan.md` (same Mac-server / iOS-client topology over Tailscale). Format: `file:Eocon/Partners/AEI_Speakers_Inc/Planning/Airlock_Pipeline/`.
Research brief: [research/brief.md](research/brief.md) (findings land in `research/findings.md`)
Tech Plan: see [tech-plan.md](tech-plan.md)
Loops: see [loop.md](loop.md)
State: see [STATE.md](STATE.md)

> Tags like `[CONFIRM Q3]` point into tech-plan § Resolved Research Facts. **All ten were answered 2026-11-15** (`research/findings.md`, all VERIFIED). They changed the plan in three ways: D3 is settled as **Tailscale Serve** (loopback bind, identity header, no ATS keys); audio auth uses a **query token**, because AVPlayer custom headers are private API; the iOS socket uses **Network.framework**, because `URLSessionWebSocketTask` drops on network change. Items marked ⚠ there are confirmed in Phase 0.

---

## Section 1: Epic Brief

### Summary

scriptCast is driven today from the Mac only: the `scriptcast-ui` window opens an episode, plays turns, and launches the Python tools through fixed presets with a confirmation dialog and reversible checkpoints. This epic puts that same control surface on an iPad or an iPhone Duo over the operator's private Tailscale network. A new Rust daemon on the Mac, `scriptcast-remote`, links the existing `scriptcast-ui` library for everything it does — episode loading, preset building, checkpoints, script edits, progress parsing, login-PATH resolution — so a job started from the iPad is byte-for-byte the same command the desktop would run. It exposes one versioned JSON protocol over a WebSocket (control and live events) plus plain HTTP range requests (turn audio, stills), reachable only from the tailnet and only for the operator's own Tailscale identity. A SwiftUI app is the client: browse episodes, read the turn table with verification status, play any turn's audio on the device, start presets with the same two-step confirmation the desktop shows, watch the live log and progress, cancel, restore checkpoints, and edit a turn's words then re-render it. The iPad and the iPhone Duo are the first-class layouts; compact iPhones are a later phase. Delivery is phased so each boundary is proven alone: a confirmation spike, a read-only server tested by a Rust test client, a read-only app, job control, editing, then hardening.

### Context & Problem

**Who's affected**
- The operator producing episodes. Renders, verify passes and repairs run for minutes to hours on the Mac; today the operator has to be at the Mac to hear a turn, read the verifier result, or start the next pass. With the iPad or Duo they can review and steer from the couch or away from home.
- The desktop app keeps working unchanged. The remote must never race it on the same episode.

**Where in the product**
- Job runner and presets: `file:Dev/Tools/scriptCast/ui/src/runner.rs:21` (`Preset`), `:160` (`JobSpec::from_preset`), `:483-488` (`Job::start`).
- Checkpoints: `file:Dev/Tools/scriptCast/ui/src/checkpoint.rs:59` (`plan_files`), `:152` (`create`), `:254` (`list`), `:338` (`restore`).
- Episode loader: `file:Dev/Tools/scriptCast/ui/src/episode.rs:126` (`Episode`), `:217` (`Episode::load`), `:195` (`find_project_root`).
- Script edits: `file:Dev/Tools/scriptCast/ui/src/script.rs:40` (`load_turns`), `:164` (`save`), `:225` (`edited_turns`).
- Progress events: Python writer `file:Dev/Tools/scriptCast/scriptcast/progress.py`; Rust reader `file:Dev/Tools/scriptCast/ui/src/progress.rs:63`.
- Tool resolution under a minimal PATH: `file:Dev/Tools/scriptCast/ui/src/cli.rs:20` (`login_path`), `:403` (`resolve_with`).

**What changes**
- Phase 0 (confirmation spike): `Job::start` stops taking an `egui::Context` and takes a waker closure instead; a throwaway `remote/spike/` binary links `scriptcast-ui` headless and runs one preset; an axum server is reached from the iPhone Duo simulator and a real iPad over Tailscale; the transport choice (Tailscale Serve HTTPS vs raw 100.x bind) is settled `[CONFIRM Q1/Q2/Q3]`.
- Phase A (read-only server): `remote/` with the protocol types, episode registry over configured roots, `list_episodes` / `open_episode` / turn pages, audio over HTTP range, the identity gate, and a Rust test client.
- Phase B (read-only app): `apple/ScriptCastRemote/` — connect, episode list, turn table, selected turn, audio playback; adaptive layout for iPad and iPhone Duo `[CONFIRM Q5/Q6]`.
- Phase C (job control): presets through a plan-then-confirm handshake, checkpoint before any synthesizing or overwriting job, live log and progress, cancel, checkpoint list and restore, and a shared episode lock with the desktop app.
- Phase D (editing): edit a turn's words from the app; the server saves through `script.rs` (hash-checked, checkpointed) and offers "Re-render edited turns" through Phase C's confirm path.
- Phase E (hardening): reconnect with event replay, background audio, launchd agent, tailnet-down and reauth states, version skew.
- Phase F (later, separate gate): compact iPhone layouts.
- No Python changes are planned. Any that turn out to be needed are proposed to the operator first.

---

## Section 2: Core Flows

## Flow 1: Connect and Browse (Phases A + B)

**Description:** The app finds the Mac on the tailnet, proves who it is, and lists episodes.

**Trigger:** The operator opens the app, or the app returns to the foreground.

**Steps:**

1. The app connects to the Mac's saved endpoint (`wss://<mac>.<tailnet>.ts.net/v1/ws` via Tailscale Serve, or `ws://100.x:PORT/v1/ws` — per D3 `[CONFIRM Q1/Q2]`).
2. The server checks the peer's Tailscale identity (Serve identity header, or LocalAPI `whois` on the peer address) against the configured owner login. Anything else gets HTTP 403 before the upgrade `[CONFIRM Q1]`.
3. The client sends `hello{protocol: 1, app_version, device}`; the server answers `welcome{protocol: 1, server_version, capabilities}` or `incompatible{min, max}`.
4. The client sends `list_episodes`; the server answers from its registry: configured project roots, each episode as an opaque `episode_id` with title, turn count, length, last render, and verification summary. Paths never cross the wire as inputs.
5. The app shows the list; tapping one sends `open_episode{episode_id}` and receives the header and the first turn page.

```mermaid
sequenceDiagram
    participant app as "Swift app (iPad / Duo)"
    participant ts as "Tailscale"
    participant srv as "scriptcast-remote (Mac)"
    participant lib as "scriptcast-ui lib"
    app->>ts: "WS upgrade /v1/ws"
    ts->>srv: "request + peer identity"
    srv->>srv: "identity gate (owner login)"
    app->>srv: "hello{protocol:1}"
    srv->>app: "welcome{capabilities}"
    app->>srv: "list_episodes"
    srv->>lib: "Episode::load per registered dir"
    srv->>app: "episodes[] (opaque ids)"
```

## Flow 2: Review a Turn (Phases A + B)

**Description:** The operator reads a turn's text and verifier result and hears it on the device.

**Trigger:** The operator selects a row in the turn table.

**Steps:**

1. The app already holds the turn page (index, speaker, text, duration, verification status, edited flag).
2. On play, `AVPlayer` requests `GET /v1/episodes/{episode_id}/turns/{index}/audio` with a short-lived audio token from the session; the server resolves the processed WAV through the episode loader and serves it with HTTP Range `[CONFIRM Q4]`.
3. Next / previous / auto-advance run on the device; nothing plays on the Mac.

```mermaid
sequenceDiagram
    participant app as "Swift app"
    participant srv as "scriptcast-remote"
    app->>srv: "GET turns/{n}/audio (Range)"
    srv->>srv: "resolve WAV via Episode"
    srv->>app: "206 Partial Content (audio/wav)"
    app->>app: "AVPlayer plays"
```

## Flow 3: Run a Preset with Confirmation (Phase C)

**Description:** The operator starts Verify, Regenerate turns, Precision insert, Repair, Render and the other desktop presets from the app with the same safety the desktop gives.

**Trigger:** The operator picks a preset (optionally with selected turns).

**Steps:**

1. The app sends `plan_job{episode_id, preset, turns}`.
2. The server builds the `JobSpec` through `JobSpec::from_preset` and the checkpoint plan through `checkpoint::plan_files`, and answers `job_plan{plan_id, command_line, synthesizes, overwrites[], checkpoint_files[], checkpoint_bytes}`. Nothing runs yet. The `plan_id` expires after 2 minutes and is bound to the episode's current state hash.
3. For a job that synthesizes or overwrites, the app shows the exact command and file list and requires an explicit Confirm. Read-only presets may auto-confirm.
4. The app sends `start_job{plan_id}`. The server re-checks the state hash, takes the episode lock, creates the checkpoint, and starts the job with `Job::start`.
5. The server streams `job_line{seq}` and `job_progress{seq}` (from the tool's progress JSONL) to every subscribed client and keeps a ring buffer for replay.
6. On exit the server releases the lock, reloads the episode, and sends `job_exited{code}` and `episode_changed`.
7. `cancel_job{job_id}` sends SIGTERM through the existing cancel path; the progress writer records `cancelled`.

```mermaid
sequenceDiagram
    participant app as "Swift app"
    participant srv as "scriptcast-remote"
    participant lib as "scriptcast-ui lib"
    participant py as "Python tool"
    app->>srv: "plan_job{preset, turns}"
    srv->>lib: "JobSpec::from_preset + plan_files"
    srv->>app: "job_plan{plan_id, command, overwrites}"
    app->>srv: "start_job{plan_id} (after Confirm)"
    srv->>srv: "state hash check + episode lock"
    srv->>lib: "checkpoint::create"
    srv->>py: "spawn via Job::start"
    py->>srv: "stdout/stderr + progress JSONL"
    srv->>app: "job_line / job_progress (seq)"
    srv->>app: "job_exited + episode_changed"
```

## Flow 4: Edit a Turn and Re-render (Phase D)

**Description:** The operator fixes a sentence on the iPad and re-renders only that turn.

**Trigger:** The operator edits a turn's body in the Selected turn view and taps Save.

**Steps:**

1. The app sends `edit_turn{episode_id, turn, new_body, script_hash}`.
2. The server rejects a stale `script_hash`, preserves any clip tag (`script::preserve_clip_tag`), checkpoints the script, and saves through `script::save` atomically.
3. The server answers `episode_changed` with the turn marked Edited.
4. "Re-render edited turns" is Flow 3 with `preset: precision_insert`.

```mermaid
sequenceDiagram
    participant app as "Swift app"
    participant srv as "scriptcast-remote"
    participant lib as "scriptcast-ui lib"
    app->>srv: "edit_turn{turn, body, script_hash}"
    srv->>lib: "hash check + preserve_clip_tag + save"
    srv->>app: "episode_changed (Edited)"
    app->>srv: "plan_job{precision_insert} (Flow 3)"
```

## Flow 5: Drop, Background and Reconnect (Phase E, Resilience Path)

**Description:** The link survives cellular hand-off, app backgrounding and a Mac sleep without losing job state.

**Trigger:** WebSocket closes, app goes to background, tailnet goes down, or the server restarts.

**Steps:**

1. The client reconnects with exponential backoff (cap 30 s) and an app-level ping every 15 s so a black-holed TCP link is noticed `[CONFIRM Q8]`.
2. On reconnect the client sends `resume{session_id, last_seq}`; the server replays buffered events after `last_seq`, or sends `replay_gap` and a fresh snapshot if the buffer rolled over.
3. Jobs never depend on the client: a job keeps running on the Mac when every client is gone.
4. Audio keeps playing in the background (`UIBackgroundModes: audio`); the control socket is allowed to drop and resumes on foreground `[CONFIRM Q7]`.
5. A Tailscale-down state ("Connect Tailscale") and an identity-rejected state ("Not your tailnet login") are distinct from "Mac unreachable".

```mermaid
sequenceDiagram
    participant app as "Swift app"
    participant srv as "scriptcast-remote"
    app--xsrv: "socket drop"
    app->>app: "backoff reconnect"
    app->>srv: "resume{session_id, last_seq}"
    srv->>app: "replayed events or replay_gap + snapshot"
```

### Artifact Output Structure

```text
Dev/Tools/scriptCast/
  plans/Remote_Control/
    plan.md  tech-plan.md  loop.md  STATE.md
    research/brief.md  research/findings.md
  ui/src/runner.rs                 # Phase 0: Job::start takes a waker, not egui::Context
  remote/                          # standalone crate (excluded from the root workspace, like ui/)
    Cargo.toml                     # depends on scriptcast-ui via path
    remote.example.toml            # bind, owner login, project roots
    spike/                         # Phase 0 throwaway
    src/main.rs                    # CLI: serve | check | print-config
    src/config.rs
    src/protocol.rs                # serde types; the wire contract
    src/registry.rs                # episode_id <-> path over configured roots
    src/identity.rs                # Tailscale identity gate
    src/http.rs                    # axum router: /v1/ws, audio, stills, health
    src/session.rs                 # per-client state, seq, replay ring
    src/jobs.rs                    # plan/confirm, lock, checkpoint, Job::start
    src/edit.rs                    # Phase D
    protocol/fixtures/*.json       # golden messages, read by Rust AND Swift tests
    tests/                         # Rust test client per phase
    launchd/com.scriptcast.remote.plist   # Phase E
  apple/ScriptCastRemote/
    ScriptCastRemote.xcodeproj     # or Package.swift + app target
    Sources/Protocol/Messages.swift       # Codable mirror of protocol.rs
    Sources/Net/RemoteClient.swift        # WS + resume + ping
    Sources/Audio/TurnPlayer.swift
    Sources/Views/EpisodeList.swift, TurnTable.swift, SelectedTurn.swift,
                  JobSheet.swift, ConfirmJob.swift, Checkpoints.swift
    Tests/ProtocolFixtureTests.swift      # decodes remote/protocol/fixtures
```

---

## Section 3: Tech Plan

See [tech-plan.md](tech-plan.md): architectural approach, decisions table, protocol data model, component boundaries, failure modes, and the research facts once resolved.

---

## Section 4: Implementation Plan

### Preamble

Implement phase by phase. Do not start a phase until the prior phase's STATE.md checklist is green and every `[CONFIRM Qn]` tag in that phase's steps is resolved in tech-plan § Resolved Research Facts. The remote never reimplements synthesis, verification, export, checkpoints or script editing: it calls the `scriptcast-ui` library. The desktop app's behaviour must not change except for the Phase 0 waker refactor and the Phase C shared lock. No Python file changes without operator approval.

### Observations

- The job runner is already headless except for repaint: `Job::start(spec, ctx: egui::Context)` (`ui/src/runner.rs:488`) passes `ctx` only to `read_pipe` (`:567`) for `ctx.request_repaint()` (`:552`, `:601`). Swapping it for `Arc<dyn Fn() + Send + Sync>` makes the runner usable from a daemon with a one-line change at each desktop call site.
- `scriptcast-ui` is already a library (`ui/src/lib.rs`) exporting `runner`, `checkpoint`, `episode`, `script`, `progress`, `cli`, `project`. `jobs.rs` (the desktop job UI) is not exported and is not needed.
- Linking the lib pulls `eframe`/`egui` into the daemon's build. Phase 0 measures the build time and binary size; a feature-gate or a `scriptcast-core` extraction is only done if that is a real problem (D2).
- The root `Cargo.toml` excludes the standalone crates (`chunk`, `fx`, `media`, `tone`, `ui`); `remote/` follows the same pattern with its own `Cargo.lock`.
- Python tools print JSON on stdout in their opt-in JSON modes and keep logs on stderr (`scriptcast/tool_json.py`); progress is an append-only JSONL file (`scriptcast/progress.py`) the Rust side already parses (`ui/src/progress.rs:63`).
- Recent episodes live inside the desktop app's eframe persistence (`ui/src/app_main.rs:67-81`), which the daemon should not read. The daemon uses its own configured project roots instead.
- Both target simulators exist on this Mac: `iPhone Duo` and the M5 iPad Pro device types.
- The Flipper plan found that Tailscale long-lived sockets need app-level ping/pong, a raw 100.x address to avoid MagicDNS races, and disabled key expiry (`file:Dev/Tools/flipperMCP/plans/tech-plan.md:169`). These are inputs to D3 and Phase E, re-checked for this topology in Q2/Q8.

### Approach

Prove each boundary alone, outermost last: the library refactor and headless job first (Phase 0), then the network server against a Rust test client with no app (Phase A), then the app against a live read-only server (Phase B), then state-changing control (Phase C), editing (Phase D) and resilience (Phase E). The Rust test client and the golden protocol fixtures stay as permanent test doubles, so the server is always testable without a device and the app is always testable against fixtures.

### Implementation Steps

**Phase 0 — Confirmation spike (steps 1–5)**

1. `ui/src/runner.rs`: change `Job::start` and `read_pipe` to take `waker: Arc<dyn Fn() + Send + Sync>`; update the desktop call sites to pass `{ let ctx = ctx.clone(); Arc::new(move || ctx.request_repaint()) }`. `cargo test` in `ui/` stays green, and the egui_kittest snapshots are unchanged.
2. `remote/spike/`: a throwaway binary depending on `scriptcast-ui` by path that loads one episode with `Episode::load`, builds `Preset::TurnIndex` (read-only) with `JobSpec::from_preset`, runs it through `Job::start` with a no-op waker, and prints the exit code. Record build time and binary size (D2).
3. Transport spike (D3 = Serve, resolved by Q1-Q3): an axum 0.8 `/v1/health` and `/v1/ws` echo bound to `127.0.0.1:8790`, published with `tailscale serve --bg --https=443 http://127.0.0.1:8790`. Log `Tailscale-User-Login` on the upgrade and on a plain GET; confirm a request with no header (direct loopback curl) is refused. Reach it from the iPhone Duo simulator and from a real iPad on cellular.
4. Client spike: a minimal SwiftUI target (iOS 27 SDK) opens `wss://<mac>.<tailnet>.ts.net/v1/ws` with `NWConnection` + `NWProtocolWebSocket` and plays a WAV through AVPlayer from a `tower-http` `ServeFile` route with a `?t=` token; seek works (206 responses in the server log); no ATS keys in Info.plist. Also confirm in the SDK headers the `onHingeChange` name and the unfolded Duo size (findings Q6 ⚠).
5. Record the D3 decision (transport and identity method) and D2 (link the lib as-is or gate it) in STATE.md. Gate G0.

**Phase A — Read-only server (steps 6–13)**

6. `remote/src/protocol.rs`: serde types for every Phase A message (envelope `{type, id?, seq?, body}`), `protocol: 1`, plus `remote/protocol/fixtures/*.json` with one golden file per message. A Rust test round-trips each fixture.
7. `remote/src/config.rs` + `remote.example.toml`: `port` (always bound on `127.0.0.1`), `owner_login`, `project_roots = [...]`, `ring_events = 5000`. Config lives at `~/Library/Application Support/scriptCast/remote.toml`. Missing owner or roots fails loudly at start.
8. `remote/src/registry.rs`: walk `project_roots` for `scriptcast.toml` projects and their episode directories; map each to an `episode_id` (stable hash of the canonical path). Inputs are ids only; any id not in the registry is `not_found`. Canonicalize and refuse symlinks out of a root.
9. `remote/src/identity.rs`: decode `Tailscale-User-Login` (RFC 2047 Q-encoding), compare with `owner_login`; a missing header (tagged node, or a direct loopback caller) or a mismatch is 403 before upgrade and on every HTTP route; unit tests with stubbed headers.
10. `remote/src/http.rs`: `/v1/health`, `/v1/ws`, `/v1/episodes/{id}/turns/{n}/audio` (`tower-http` `ServeFile`: 206 + `Accept-Ranges`/`Content-Range`, `audio/wav`; auth by identity header plus a short-lived per-session token in `?t=`, since AVPlayer custom headers are private API — Q4), `/v1/episodes/{id}/stills/{name}` (allowlisted dirs only).
11. `remote/src/session.rs`: `hello`/`welcome`/`incompatible`, `list_episodes`, `open_episode` (header + verification summary), `turns{offset, limit}` paging, `error{code, message}`. Logs go to stderr / the unified log, never into the protocol.
12. `remote/src/main.rs`: `scriptcast-remote serve | check | print-config`. `check` prints the resolved transport, identity method, roots, and episode count.
13. `remote/tests/phase_a.rs`: a Rust WebSocket test client asserts (a) a non-owner identity is rejected before upgrade, (b) hello with a wrong protocol gets `incompatible`, (c) `list_episodes` over a fixture root returns the fixture episodes, (d) an unknown or path-like `episode_id` is `not_found`, (e) audio Range returns 206 with the right bytes, (f) a still outside the allowlist is 404.

**Phase B — Read-only app (steps 14–20)**

14. `apple/ScriptCastRemote/`: SwiftUI app, iPadOS + iPhone targets in one universal app, built with the current SDK so the iPhone Duo gets its native layout instead of iPad fallback `[CONFIRM Q5]`. Swift 6 strict concurrency.
15. `Sources/Protocol/Messages.swift`: Codable mirror of `protocol.rs`; `Tests/ProtocolFixtureTests.swift` decodes every file in `remote/protocol/fixtures/` (shared by path, not copied).
16. `Sources/Net/RemoteClient.swift` (`NWConnection` + `NWProtocolWebSocket`, which handles Wi-Fi↔cellular path changes — Q8): connect, hello, request/response by `id`, event stream by `seq`; endpoint and connection state in a settings screen.
17. Views: `EpisodeList`, `TurnTable` (speaker, text, duration, verification badge, edited marker; search and speaker filter), `SelectedTurn`. Layout: `NavigationSplitView` with three columns on iPad, two on the Duo unfolded, one when the Duo is folded or the window is compact `[CONFIRM Q6]`.
18. `Sources/Audio/TurnPlayer.swift`: AVPlayer over the audio URL; play/pause, next/previous, auto-advance; hardware keyboard Space / Up / Down on iPad to match the desktop keys.
19. Accessibility: OpenDyslexic as the app font (bundled, same file the desktop uses, license checked in ACKNOWLEDGEMENTS.md), Dynamic Type, VoiceOver labels on rows and badges.
20. Tests: protocol fixture tests; a UI test against a fixture server (the Phase A server over a fixture root) on the iPad Pro 13-inch (M5) and iPhone Duo simulators, driven through argent; screenshots of each layout into `plans/Remote_Control/evidence/`.

**Phase C — Job control (steps 21–28)**

21. Protocol: `plan_job`, `job_plan`, `start_job`, `job_started`, `job_line`, `job_progress`, `job_exited`, `cancel_job`, `list_jobs`, `episode_changed`, `list_checkpoints`, `plan_restore`, `restore_checkpoint`. Fixtures for each.
22. `remote/src/jobs.rs` plan step: `JobSpec::from_preset` + `checkpoint::plan_files`; the `plan_id` binds preset, turns, and an episode state hash (manifest + render_state + script mtime and size); expires after 120 s.
23. Start step: re-check the state hash (`stale_plan` on mismatch), take the episode lock, `checkpoint::create`, `Job::start`, emit `job_started`.
24. Episode lock: a lock file in the episode directory (`.scriptcast.lock`, `flock`), taken by the remote for every job, and — in the same phase — by the desktop app around its own jobs, so either side refuses with "busy on <host/app>" instead of racing. This is the one desktop behaviour change in Phase C.
25. Event fan-out: stdout/stderr lines and progress JSONL events get a per-session `seq` and go to a ring buffer; `list_jobs` shows running and recent jobs to a client that connects mid-job.
26. Cancel and restore: `cancel_job` through the existing child kill path; `plan_restore` then `restore_checkpoint{plan_id}` through `checkpoint::restore`, both lock-taking.
27. App: preset picker (only presets the desktop offers for the episode's state), `ConfirmJob` sheet showing command line, overwrites and checkpoint size, `JobSheet` with live log and progress bar and ETA, Cancel, `Checkpoints` list with Restore.
28. Tests `remote/tests/phase_c.rs`: (a) `start_job` without a plan is refused; (b) an expired or stale plan is refused; (c) a synthesizing plan creates the checkpoint before spawn (assert order); (d) a second job on a locked episode is refused, including when the desktop holds the lock; (e) cancel yields `job_exited` with the cancelled state; (f) a client connecting mid-job sees the job via `list_jobs` and replays lines. Use read-only presets and a fixture tool in tests; no real synthesis in CI.

**Phase D — Editing (steps 29–32)**

29. Protocol: `get_turn_text`, `edit_turn`, `edit_result`; fixtures.
30. `remote/src/edit.rs`: `script::load_turns`, stale `script_hash` → `stale_script`, `script::preserve_clip_tag`, checkpoint the script, `script::save`; under the episode lock.
31. App: edit mode in `SelectedTurn`; Save; Edited marker; "Re-render edited turns" calls Flow 3 with `precision_insert`.
32. Tests: a stale-hash edit is refused; a clip tag is preserved; the saved script matches what the desktop would write for the same edit (compare against `script::splice`).

**Phase E — Hardening (steps 33–38)**

33. Reconnect: client backoff (1 s → 30 s cap, jitter), 15 s ping, `resume{session_id, last_seq}` with replay or `replay_gap` + snapshot `[CONFIRM Q8]`.
34. Background: `UIBackgroundModes: audio`; Now Playing info and remote commands for turn playback; control socket drops in background and resumes on foreground `[CONFIRM Q7]`.
35. Distinct states: Tailscale not connected, identity rejected, Mac unreachable, protocol incompatible, each with its own message and action.
36. launchd: `remote/launchd/com.scriptcast.remote.plist` user agent, `KeepAlive`, logs to `~/Library/Logs/scriptCast/remote.log`; the tool PATH comes from `cli::login_path` (launchd's minimal PATH is the known trap); the agent binds loopback at once and needs no Tailscale ordering (Serve forwards once the tailnet is up — Q2); `check` reports whether `tailscale serve status` shows the route.
37. Version skew: the app shows "update the Mac" / "update the app" from `incompatible`; `capabilities` gate optional features.
38. Tests: kill the socket mid-job and assert replay without duplicates or gaps; overflow the ring and assert `replay_gap` + snapshot; restart the server and assert the client returns to a consistent state; Mac sleep and wake on a real device, recorded in STATE.md.

**Phase F — Compact iPhone (later, gated by G-F)**

39. Single-column layout for compact width; job sheet and confirm sheet as full-screen covers; test on the smallest supported iPhone simulator.

### Data Flow Summary

```mermaid
flowchart LR
    app["Swift app (iPad / Duo)"] -->|"WS JSON v1"| gate["identity gate"]
    app -->|"HTTP Range audio"| gate
    gate --> srv["scriptcast-remote"]
    srv --> reg["registry (episode_id)"]
    srv --> lib["scriptcast-ui lib: episode, runner, checkpoint, script"]
    lib -->|"spawn"| py["Python tools"]
    py -->|"stdout/stderr + progress JSONL"| srv
    srv -->|"events (seq, replay ring)"| app
    desk["scriptcast-ui desktop"] -.->|"shared .scriptcast.lock"| lib
```

### Files Modified

| Path | Phase | Purpose |
|---|---|---|
| `ui/src/runner.rs` (+ desktop call sites) | 0 | waker instead of `egui::Context` |
| `remote/spike/` | 0 | throwaway headless + transport spikes |
| `remote/Cargo.toml`, `remote.example.toml` | A | crate, config contract |
| `remote/src/{protocol,config,registry,identity,http,session,main}.rs` | A | read-only server |
| `remote/protocol/fixtures/*.json` | A–D | golden wire messages |
| `remote/tests/phase_a.rs` | A | Rust test client |
| `apple/ScriptCastRemote/` | B | SwiftUI app |
| `remote/src/jobs.rs`, `remote/tests/phase_c.rs` | C | plan/confirm, lock, checkpoints, events |
| `ui/src/` (lock around desktop jobs) | C | shared episode lock |
| `remote/src/edit.rs` | D | turn edits |
| `remote/launchd/com.scriptcast.remote.plist` | E | user agent |
| `README.md`, `CHANGELOG.md` (`## [Unreleased]`) | B–E | setup, security model |

---

## Section 5: Plan Audit

Filled after each phase completes. One row per implementation step.

| Step | Planned outcome | Actual | Deviation |
|---|---|---|---|
| 1–39 | (see Section 4) | _pending_ | _pending_ |
