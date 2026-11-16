Phase 0 fix round 1. Same PROHIBITIONS as the original brief (no git, no network, CARGO_HOME="$PWD/.cargo-home" + --offline, no tailscale config changes, no devices, logs under remote/spike/logs/).

The orchestrator re-ran everything. The ui/ refactor is accepted (ui tests pass except `stage_scroll`, which fails identically on dev and is not yours; leave it). Three things do not compile:

1. remote/spike/transport/src/lib.rs:31 — E0308: `ServeFile` returns `Response<ServeFileSystemResponseBody>` but the handler returns `axum::response::Response` (`Response<Body>`). Map the body (e.g. `.map(Body::new)` / `into_response()`) so both arms are `Response<Body>`.
2. remote/spike/headless/src/main.rs:16 — E0277: `Episode::load(...)?` returns `LoadError`, not `String`. Use `.map_err(|e| e.to_string())?` (or return `Box<dyn Error>`).
3. remote/spike/ios/ScriptCastRemoteSpike/ScriptCastRemoteSpikeApp.swift:21 — "Consecutive statements on a line must be separated by ';'". The file packs many statements onto very long lines. Rewrite the Swift sources with normal formatting: one statement per line, separate types in their own files if clearer.

Then, and only then, report — each command must run to completion; do not stop while a build is still compiling:
- `cargo test --offline` in remote/spike/ → paste the `test result` lines (all six transport cases must be real tests that run).
- `/usr/bin/time -p cargo build --release --offline -p spike-headless` → real time, plus `ls -l target/release/spike-headless`.
- run `target/release/spike-headless ../../ui/tests/fixtures/episode_small` → paste stdout and the last stderr lines.
- the xcodebuild command from the original brief → paste the `** BUILD ... **` line.
- update remote/spike/NOTES.md with these results.
