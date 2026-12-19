# Phase 0 — scriptCast Remote confirmation spike

## PROHIBITIONS (read first)
- Do NOT run `git` in any form. Do not commit; the orchestrator commits after review.
- Work only inside this worktree. Do not touch Python files, `.cargo-home/` contents, or anything outside `ui/src/runner.rs`, `ui/src/phase_j.rs`, `ui/tests/runner_presets.rs`, and `remote/spike/`.
- No network. Every crate is already in `./.cargo-home`. ALWAYS build with `CARGO_HOME="$PWD/.cargo-home"` (absolute path of this worktree) and `--offline`. If you need a crate that is not there, STOP and report its name and version; do not work around it.
- Do NOT run `tailscale` commands that change configuration (`serve`, `up`, `down`, `set`). Read-only `tailscale status` / `tailscale ip -4` are allowed.
- Do not boot simulators or touch devices. Building the iOS spike is enough; the orchestrator runs it.
- Redirect all `cargo` and `xcodebuild` output to files under `remote/spike/logs/` and read only the tail.

## Context
A Rust daemon (`scriptcast-remote`) will link the `scriptcast-ui` library (`ui/src/lib.rs`) to run scriptCast jobs for an iPad / iPhone Duo app over Tailscale Serve. Phase 0 proves the pieces before the real server is built. Decisions already made: standalone daemon; link `scriptcast-ui` by path; transport = Tailscale Serve (server binds `127.0.0.1:8790`, `tailscale serve --bg --https=443 http://127.0.0.1:8790` publishes it, caller identity arrives in the `Tailscale-User-Login` header on every request including the WebSocket upgrade; a request without it must be refused).

Skeleton manifests already exist: `remote/spike/Cargo.toml` (workspace), `remote/spike/headless/` (depends on `scriptcast-ui`), `remote/spike/transport/` (axum 0.8.9 with `ws`, tokio, tower-http 0.7.1 `fs`, serde, serde_json, tokio-tungstenite 0.30, futures-util). Their `main.rs` files are stubs. `remote/spike/Cargo.lock` is resolved; keep those versions.

## Tasks

1. **Waker refactor.** `ui/src/runner.rs`: `Job::start(spec: &JobSpec, ctx: egui::Context)` (line 488) and `read_pipe(..., ctx: egui::Context, ...)` (line 567) use `ctx` only for `ctx.request_repaint()` (lines 552, 601). Replace the parameter with `waker: Arc<dyn Fn() + Send + Sync>` (define `pub type Waker = Arc<dyn Fn() + Send + Sync>;` in runner.rs). Update the call sites: `ui/src/phase_j.rs:805` (pass a closure that calls `ctx.request_repaint()`), and the five calls in `ui/tests/runner_presets.rs` (lines 188, 198, 216, 297, 326; pass `Arc::new(|| {})`). Grep again for any other `Job::start` caller. Behaviour must not change. Then run `cargo test --offline` in `ui/` and report the summary lines. egui_kittest snapshot files in `ui/tests/snapshots/` must stay byte-identical (do not run with snapshot-update env vars).

2. **Headless spike** (`remote/spike/headless/src/main.rs`). Args: `<episode_dir> [preset]` (default `turn-index`). Load with `scriptcast_ui::episode::Episode::load` (episode.rs:217), build `runner::Preset` from the name (`Preset::parse`), build the spec with `JobSpec::from_preset` (runner.rs:160) using the same `Commands` resolution the desktop uses (find how `phase_j.rs` / `app_main.rs` obtain `Commands` and reuse that function; do not hand-build a command line), start it with `Job::start(&spec, Arc::new(|| {}))`, print each `JobEvent::Line` to stderr and the final exit code to stdout as one JSON line `{"exit": <code>}`. Use the fixture project `ui/tests/fixtures/` (episode `ui/tests/fixtures/episode_small`). If the preset fails only because the Python tool cannot be resolved inside your sandbox, report that exactly; the orchestrator will run it on the host. Then report: clean `cargo build --release --offline` wall time for the headless binary (measure with `/usr/bin/time -p`) and the release binary size (`ls -l`).

3. **Transport spike** (`remote/spike/transport/src/main.rs`). axum 0.8 (routes use `/{param}`):
   - bind `127.0.0.1:8790` only (configurable with `--port`); never `0.0.0.0`.
   - middleware: read `Tailscale-User-Login`; if missing, or not equal to `--owner <login>` (decode RFC 2047 `=?utf-8?q?...?=` if present), return 403; log the decision to stderr.
   - `GET /v1/health` → `{"ok":true,"login":"<caller>"}`.
   - `GET /v1/ws` → WebSocket upgrade; echo text frames; reply to pings.
   - `GET /v1/audio/{name}?t=<token>` → `tower_http::services::ServeFile` for a WAV under `--audio-dir` (reject names containing `/` or `..`; token must equal `--token`); confirm Range gives 206 with `Content-Range`, `Accept-Ranges: bytes`, `Content-Type: audio/wav`.
   - an integration test under `transport/tests/` that starts the server on a random loopback port and asserts: no header → 403; wrong login → 403; right login → health 200; WS upgrade with right login echoes a frame (use tokio-tungstenite as the client); `Range: bytes=0-99` on a fixture WAV → 206 and 100 bytes; bad token → 403; `..` name → 404/400. Use a WAV from `ui/tests/fixtures/episode_small/Samples` (find one).

4. **iOS spike** (`remote/spike/ios/`). A minimal SwiftUI app (Swift 6, iOS 27 SDK, universal iPhone + iPad, SwiftUI `App` lifecycle, a launch screen via `UILaunchScreen` in Info.plist, NO `NSAppTransportSecurity` keys). One screen: a URL field (default `wss://HOST.ts.net/v1/ws`), Connect, a log list. Use `NWConnection` with `NWProtocolWebSocket.Options` (auto-reply ping on), send "hello" and show the echo. A second field for an audio URL and Play / Seek-to-50% buttons using `AVPlayer`. Make the project buildable from the command line (an `.xcodeproj` or an XcodeGen-free approach you can generate by hand; keep it simple). Build with:
   `xcodebuild -project <...> -scheme <...> -destination 'generic/platform=iOS Simulator' -derivedDataPath remote/spike/ios/DerivedData build > remote/spike/logs/ios-build.log 2>&1`
   Also: search the iOS 27.2 SDK headers / swiftinterface (`xcrun --sdk iphoneos --show-sdk-path`) for `onHingeChange` and `UIHingeInteraction` and report whether each exists and its exact signature.

5. **Notes.** Write `remote/spike/NOTES.md`: what you ran, pass/fail per task with the tail of each log, headless build time and size, the `Commands` resolution function you reused (file:line), the hinge API search result, and anything the sandbox blocked.

## Acceptance (the orchestrator re-runs these; your report is not evidence)
- `cargo test --offline` green in `ui/`; `ui/tests/snapshots/` unchanged; no `egui` type in `Job::start` / `read_pipe` signatures.
- `cargo test --offline` green in `remote/spike/` (transport integration test covers all six cases).
- iOS spike builds for the simulator with no ATS keys.
- `NOTES.md` present with the items above.
