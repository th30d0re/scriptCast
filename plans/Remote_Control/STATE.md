# scriptCast Remote — Implementation State

Audit trail. Filled by verifier runs. One section per phase.

## Research gate

- Brief: `research/brief.md`. Findings: `research/findings.md` — returned 2026-11-15 (agy `gemini-3.8-flash-high`), 75 facts VERIFIED, 0 UNVERIFIED. Reviewed by Claude; values in tech-plan § Resolved Research Facts.

| Q | Fact | Needed by | Status |
|---|---|---|---|
| Q1 | Tailscale Serve identity headers | 0 / A | ✅ |
| Q2 | Serve vs direct bind under launchd | 0 / E | ✅ |
| Q3 | ATS for 100.x and `*.ts.net` | 0 / B | ✅ (CIDR exception claim doubtful; moot under Serve) |
| Q4 | AVPlayer + Range + auth for WAV | 0 / A / B | ✅ |
| Q5 | iPhone Duo SDK requirement | B | ✅ |
| Q6 | iPhone Duo size classes / fold states | B | ✅ folded size confirmed on local sim; ⚠ unfolded size + `onHingeChange` checked in Phase 0 |
| Q7 | iOS background audio + socket limits | E | ✅ |
| Q8 | WS client + keepalive on iOS | B / E | ✅ |
| Q9 | axum / tungstenite versions | A | ✅ |
| Q10 | flock across processes | C | ✅ |

## Phase 0 — Confirmation spike

- Status: **complete 2026-11-16** — all 5 checks green; branch `w-remote-p0` awaiting commit/merge
- Round 0 verification (Claude, 2026-11-15): `ui/` waker refactor accepted — diff reviewed, `cargo test --offline --no-fail-fast` 17 binaries ok; the one failure `stage_scroll` (snapshot diff 81 873 px) reproduces identically on `dev` → pre-existing, not Phase 0. Snapshots unchanged. Spike transport, headless and iOS did not compile (worker reported "passed" for ui only and stopped mid-build). Resumed for fixes.
- Tooling finding: `stage_dispatch resume` builds `codex exec resume` with no sandbox flag; with no `sandbox_mode` in `~/.codex/config.toml` the resumed session is read-only. Resumed directly with `-c sandbox_mode="workspace-write"`.
- Fix round 1 (2026-11-15): Codex hit its OpenAI usage limit (resets 2026-11-16 01:27) after writing the fixes; verified on disk by Claude:
  - transport: `cargo test --offline` in `remote/spike/` → 7 passed (missing header 403, wrong login 403, RFC 2047 login ok, WS echo + ping/pong, Range `0-99` → 206 with `Content-Range`/`Accept-Ranges`/`audio/wav` and the exact 100 bytes, bad token 403, `%2E%2E` rejected). Bind is hard-coded `Ipv4Addr::LOCALHOST`.
  - headless: release binary 1.4 MB; from-scratch release build ≈ 144 s (measured through all deps up to the round-0 compile error); incremental 2.2 s → **D2 holds** (link scriptcast-ui as-is). Run on a scratch copy of `ui/tests/fixtures/episode_small`: tool resolved via `cli::resolve_with_flags`, spawned, stderr streamed, `{"exit":1}` — the Python tool failed only because the fixture `script.md` has no speaker turns; fixture unchanged.
  - iOS: `** BUILD SUCCEEDED **` for the iOS Simulator; Swift 6, device family 1,2, `NWProtocolWebSocket` with `autoReplyPing`, AVPlayer + seek, `UILaunchScreen`, **no ATS keys**. Code signing is off (simulator only; a device run needs a team).
  - hinge APIs (worker's SDK search, iOS 27.2): `onHingeChange(isEnabled:_:)` with `(DeviceHingeContext, DeviceHingeContext)` and `UIHingeInteraction(updateHandler:)` both exist (27.1+).
- Follow-up for Phase A: the headless spike copies the desktop's tool-name list from `App::refresh_commands` (`ui/src/jobs.rs:423`); expose that list from the lib instead so the remote cannot drift (drift guard D2).

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | `ui/` tests green after waker refactor; snapshots unchanged | ✅ | `stage_scroll` pre-existing failure on dev |
| 2 | Headless spike runs a read-only preset; fixture unchanged | ✅ | job plumbing proven; tool exit 1 from stub fixture script |
| 3 | Transport reachable from iPhone Duo sim + real device | ✅ | 2026-11-16: Serve on (`https://your-mac.tailnet.ts.net`, valid cert). iPhone Duo sim (iOS 27.3) Safari → /v1/health showed owner login. Real device: operator confirmed health shows their login (2026-11-16) |
| 4 | Identity of peer visible and checkable | ✅ | via Serve: forged `Tailscale-User-Login` replaced by real login; loopback with no header → 403; Range 206 (100 B), bad token 403, WS upgrade 101 |
| 5 | D2 (build cost) and D3 (transport) recorded | ✅ | D2 holds; D3 Serve, code ready |

### Gate G0 (D1 daemon, D2 lib link, D3 transport): **passed 2026-11-15** — operator: "Confirm, dispatch 0" (D1 standalone daemon, D2 link scriptcast-ui, D3 Tailscale Serve). D2 is still measured in Phase 0 step 2; a bad build cost re-opens it.

## Phase A — Read-only server

- Status: **not started**

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | Files 6–13 exist; `cargo test` green | ⬜ | |
| 2 | `check` output correct | ⬜ | |
| 3 | Non-owner rejected before upgrade | ⬜ | |
| 4 | Path-like / unknown ids → not_found | ⬜ | |
| 5 | Audio Range 206 correct | ⬜ | |
| 6 | No `Command::new` in `remote/src` | ⬜ | |

## Phase B — Read-only app

- Status: **not started**

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | Builds for iPad Pro 13 (M5) and iPhone Duo | ⬜ | |
| 2 | Connect → list → open → play | ⬜ | |
| 3 | Layout screenshots (iPad ×2, Duo ×2) | ⬜ | |
| 4 | Fixture decode tests green | ⬜ | |
| 5 | VoiceOver labels | ⬜ | |

## Phase C — Job control

- Status: **not started**

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | phase_c tests (a)–(f) | ⬜ | |
| 2 | Desktop ↔ remote lock both ways | ⬜ | |
| 3 | Plan → confirm → run → cancel → restore from app | ⬜ | |
| 4 | Mid-job reconnect sees job | ⬜ | |
| 5 | Desktop snapshots unchanged | ⬜ | |

### Gate G-C (lock change + preset list reviewed): _pending_

## Phase D — Editing

- Status: **not started**

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | Stale hash refused; clip tag kept; bytes match splice | ⬜ | |
| 2 | Edit → Edited marker → re-render confirm | ⬜ | |

## Phase E — Hardening

- Status: **not started**

| # | Check | Result | Notes |
|---|---|---|---|
| 1 | Replay without dup/gap | ⬜ | |
| 2 | Ring overflow → replay_gap | ⬜ | |
| 3 | Server restart recovery | ⬜ | |
| 4 | Background audio on device | ⬜ | |
| 5 | Distinct error states | ⬜ | |
| 6 | launchd agent resolves tools | ⬜ | |

### Gate G-E (launchd agent at login): _pending_

## Phase F — Compact iPhone

- Status: **gated (G-F)**

## Blockers

- None blocking Phase 0. Research gate passed 2026-11-15.
- For G0: confirm D1 (standalone daemon), D2 (link scriptcast-ui), D3 (Tailscale Serve, now recommended by research).
