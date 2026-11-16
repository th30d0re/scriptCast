# scriptCast Remote — Implementation Loops

Source plan: [`plan.md`](plan.md)
Source tech plan: [`tech-plan.md`](tech-plan.md)
Precedents: `file:Dev/Tools/flipperMCP/plans/loop.md` (same topology), `file:Dev/Tools/scriptCast/plans/Laya_Router/loop.md` (dispatch conventions).
Planning format: modelled on `file:Eocon/Partners/AEI_Speakers_Inc/Planning/Airlock_Pipeline/loop.md`.

Standing constraints for every runner: Codex dispatches always pass `-m` and run as `codex exec ... < /dev/null`; dispatch through `python -m scriptcast.tools.stage_dispatch start --agent … --model … --episode /Users/emmanuel/Dev/Tools/briefs`; each worker in its own `../scriptCast-w-<task>` worktree from `dev`; workers do not run `git` beyond their worktree's commits, never push or merge; no Python file changes; no change to desktop behaviour outside the steps that name it; redirect `cargo` / `xcodebuild` output to a file and read the tail.

Each loop is an implementer prompt followed by a verifier prompt. The verifier is the operator or Claude, running the checks directly; a worker's self-report is never evidence. Resume the implementer's session for fixes; never cold-start a fix. Three fix rounds, then escalate. Record session ids in `plans/Remote_Control/sessions.md`.

---

## Active Loops

| Loop | Pattern | Worker | Status | Trigger | Produces |
|---|---|---|---|---|---|
| R — Research | Runner + Claude review | agy `gemini-3.8-flash-high` (web) | **Complete** 2026-11-15 | Plan accepted | `research/findings.md`, Q1–Q10 tagged VERIFIED/UNVERIFIED |
| 0 — Confirmation spike | Implementer + verifier | Codex `gpt-5.6-terra` | **Complete** 2026-11-16 | Findings in | waker refactor, `remote/spike/`, D2/D3 decisions |
| A — Read-only server | Implementer + verifier | Codex `gpt-5.6-sol` medium | Blocked on 0 + G0 | Gate G0 passed | `remote/` server, fixtures, `tests/phase_a.rs` |
| B — Read-only app | Implementer + verifier | Codex `gpt-5.6-sol` medium (SwiftUI); verifier drives simulators via argent | Blocked on A | Phase A green; Q5/Q6 resolved | `apple/ScriptCastRemote/`, layout screenshots |
| C — Job control | Implementer + verifier | Resume the Phase A session (server) + resume Phase B session (app) | Blocked on A, B | A and B green | `jobs.rs`, shared lock, confirm UI, `tests/phase_c.rs` |
| D — Editing | Implementer + verifier | Cursor `auto` (small, well-bounded) | Blocked on C | C green | `edit.rs`, edit mode, tests |
| E — Hardening | Implementer + verifier | Codex `gpt-5.6-terra` | Blocked on C | C green (D may run beside it) | reconnect/replay, background audio, launchd agent |
| F — Compact iPhone | Implementer + verifier | Cursor `auto` | Gated (G-F) | Operator asks | compact layouts |

### Dispatch waves

- **Wave 1:** R (agy).
- **Wave 2:** 0 (Codex). Gate G0.
- **Wave 3:** A (Codex).
- **Wave 4:** B (Codex, app worktree) — files disjoint from A's follow-ups.
- **Wave 5:** C server and C app as two resumed sessions, server first; app starts once `remote/protocol/fixtures/` for Phase C are merged.
- **Wave 6:** D and E in parallel (disjoint: `edit.rs` + edit views vs. `session.rs` replay + `RemoteClient` + launchd).

---

## Prerequisites

- Tailscale on the Mac and the iPad / iPhone Duo, same tailnet, `tailscale status` shows both; key expiry disabled on the Mac node.
- Tailscale Serve allowed on the tailnet (HTTPS certificates enabled) if D3 picks Serve.
- Xcode with the current iOS SDK; the `iPhone Duo` and `iPad Pro 13-inch (M5)` simulator device types (present on this Mac, checked 2026-11-15).
- Rust toolchain; `ui/` builds (`cargo build` in `ui/`).
- A fixture project root with one small rendered episode for tests (copy of a short episode, no private content), at `remote/tests/fixtures/project/`.
- Argent for simulator QA in Phase B onward.

## Human gates

- **G0 (after Phase 0):** operator confirms D1 (daemon), D2 (link the lib), D3 (transport + identity method).
- **G-C (before Phase C merges):** operator reviews the shared-lock change to the desktop app and the list of presets the remote may start. Synthesizing presets stay behind the confirm sheet.
- **G-E (before installing the launchd agent):** operator confirms the agent may start at login.
- **G-F:** operator asks for compact iPhone support.

## Circuit breakers

- Max 3 fix rounds per phase, then escalate.
- Stop if any `[CONFIRM Qn]` a step needs is still UNVERIFIED.
- Stop if a change would make `remote/` build a tool command line itself (drift guard, tech-plan D2).
- Stop if a Phase C test would run real synthesis.

## Budget

- Research: one agy run. Re-dispatch only the UNVERIFIED load-bearing questions.
- Phase 0: spikes only, under `remote/spike/` plus the single `runner.rs` refactor.
- Briefs quote the plan steps and `file:line` refs; do not say "read plan.md".

---

## Loop R — Research

### Runner prompt

```text
PROHIBITIONS: Do not run git. Write only plans/Remote_Control/research/findings.md. Do not install anything.

Answer every question in plans/Remote_Control/research/brief.md under its own `## Qn` heading. Cite a URL (and file path + commit for source code) for each fact. Tag each fact VERIFIED (you opened the source) or UNVERIFIED. Write UNKNOWN rather than guess.
```

### Review (Claude)

1. Every Q1–Q10 present; load-bearing Q1–Q4 VERIFIED or re-dispatched.
2. Copy each resolved value into tech-plan § Resolved Research Facts and STATE.md.
3. Settle D3 if Q1–Q3 make the choice clear; otherwise list both options for G0.

---

## Phase 0 — Confirmation spike

### Implementer prompt

```text
Do Phase 0 of plans/Remote_Control/plan.md, steps 1-5. Spikes only, plus one refactor.

Facts (from tech-plan § Resolved Research Facts): <paste Q1-Q4 rows>.

1. ui/src/runner.rs: Job::start(spec, ctx: egui::Context) (line 488) and read_pipe(..., ctx) (line 567) use ctx only for ctx.request_repaint() (lines 552, 601). Replace the parameter with `waker: Arc<dyn Fn() + Send + Sync>`. Update every desktop call site to pass a closure that calls request_repaint. Run `cargo test` in ui/ (output to a file; report the tail). Snapshots must be unchanged.
2. remote/spike/headless: a binary with scriptcast-ui as a path dependency. Load one fixture episode with Episode::load (episode.rs:217), build Preset::TurnIndex with JobSpec::from_preset (runner.rs:160), run it with Job::start and a no-op waker, print the exit code. Report clean build time and release binary size.
3. remote/spike/transport: axum /health and /ws echo. Variant (a): bind 127.0.0.1:8790 and publish with `tailscale serve`; log the identity headers seen. Variant (b): bind the address from `tailscale ip -4`; resolve the peer with `tailscale whois --json <ip>`. Read the IP at runtime.
4. remote/spike/ios: a minimal SwiftUI app that opens the WS and plays a WAV over HTTP Range from variant (a) and (b). Note any ATS exception needed.
5. Write remote/spike/NOTES.md: build cost (D2), which transport worked from the iPhone Duo simulator and a real device, identity method, ATS result.

Constraints: no Python changes; no files outside ui/src/runner.rs, its call sites, and remote/spike/.
```

### Verifier prompt

```text
Verify Phase 0.
1. `cargo test` in ui/ green; snapshot files unchanged (git diff --stat ui/tests/snapshots is empty).
2. grep shows no egui type in Job::start / read_pipe signatures.
3. Run remote/spike/headless yourself; exit code 0; no file in the fixture episode changed.
4. Reach /health over the chosen transport from the iPhone Duo simulator (argent) and from a real device; confirm a non-owner identity is visible as such in the logs.
5. NOTES.md states D2 and D3 with evidence.
Record in STATE.md; raise Gate G0.
```

---

## Phase A — Read-only server

### Implementer prompt

```text
Implement Phase A of plans/Remote_Control/plan.md, steps 6-13, in remote/.

Decisions: D3 = <from G0>. Protocol envelope and error codes: tech-plan § Data Model (paste it). Config shape: tech-plan § Config (paste it).

Steps 6-13 as written (paste them). Notes:
- Preset names and episode logic come from scriptcast-ui; remote/src/ has no Command::new.
- Ids only on the wire; registry canonicalizes and refuses symlinks leaving a root.
- Logs to stderr; never into WS frames.
- Tests use remote/tests/fixtures/project/; output to a file, report the tail.
```

### Verifier prompt

```text
Verify Phase A.
1. All step 6-13 files exist; `cargo test` in remote/ green.
2. Run `scriptcast-remote check` against the fixture config; output names transport, identity method, roots, episode count.
3. Re-run phase_a tests (a)-(f) yourself; additionally try `episode_id = "../../etc"` and a percent-encoded path: both not_found.
4. grep remote/src for Command::new and Python tool names: none.
5. Each fixture JSON round-trips in Rust.
Record in STATE.md.
```

---

## Phase B — Read-only app

### Implementer prompt

```text
Implement Phase B of plans/Remote_Control/plan.md, steps 14-20, in apple/ScriptCastRemote/.

Facts: Q5, Q6 rows (paste). Protocol: the files in remote/protocol/fixtures/ are the contract; decode them by relative path in tests, do not copy them.

Steps 14-20 as written (paste them). Notes:
- Swift 6 strict concurrency; RemoteClient is an actor.
- Layout: NavigationSplitView 3 / 2 / 1 columns by available width; never branch on device model strings.
- OpenDyslexic: reuse the font file the desktop bundles (ui/assets); confirm its license line in ACKNOWLEDGEMENTS.md.
- xcodebuild output to a file; report the tail.
```

### Verifier prompt

```text
Verify Phase B (Claude drives simulators with argent; read argent-device-interact first).
1. Build for iPad Pro 13-inch (M5) and iPhone Duo simulators.
2. Start the Phase A server on the fixture root; connect; list episodes; open one; play a turn (audio heard / AVPlayer state playing); Space / Up / Down on iPad hardware keyboard.
3. Screenshot each layout: iPad landscape + portrait, Duo unfolded, Duo folded. Save to plans/Remote_Control/evidence/phase-b/.
4. ProtocolFixtureTests decode every fixture.
5. VoiceOver labels present on rows and badges (describe output).
Record in STATE.md.
```

---

## Phase C — Job control

### Implementer prompt (server — resume Phase A session)

```text
Implement Phase C server steps 21-26 and 28 of plans/Remote_Control/plan.md.

Plan binding and lock rules: tech-plan D8, D9, Validation Notes (paste). Steps as written (paste).
- The state hash covers episode_manifest.json, render_state.json, the script file, stress.json.
- The desktop lock change is limited to taking/releasing .scriptcast.lock around job start/exit and script save in ui/; show "busy" in the existing job error path.
- Tests use read-only presets and a fixture tool; no real synthesis.
```

### Implementer prompt (app — resume Phase B session)

```text
Implement Phase C app step 27 against the merged Phase C fixtures. ConfirmJob shows command_line, overwrites, checkpoint size; Confirm is required when synthesizes or overwrites is true. JobSheet: live log (virtualised), progress, ETA, Cancel. Checkpoints: list + Restore with its own confirm.
```

### Verifier prompt

```text
Verify Phase C.
1. phase_c tests (a)-(f) green, re-run yourself.
2. With the desktop app open on the fixture episode, start a job from the desktop; the app's start_job gets busy; and the reverse.
3. From the iPad simulator: plan Verify on the fixture episode, confirm, watch lines and progress, cancel; job_exited shows cancelled; checkpoint list shows the checkpoint; restore it.
4. Disconnect the app mid-job; reconnect; the job is listed and lines continue.
5. Desktop snapshots unchanged.
Record in STATE.md; Gate G-C.
```

---

## Phase D — Editing

### Implementer prompt

```text
Implement Phase D steps 29-32. Use script::load_turns (script.rs:40), script::preserve_clip_tag (:273), script::save (:164) under the episode lock. Re-render goes through the Phase C plan/confirm path with preset precision_insert.
```

### Verifier prompt

```text
Verify Phase D.
1. Stale script_hash refused; clip tag preserved; saved bytes equal script::splice output for the same edit.
2. On the simulator: edit a turn, save, Edited marker appears in the app and in the desktop after reload; Re-render shows the confirm with precision_insert.
Record in STATE.md.
```

---

## Phase E — Hardening

### Implementer prompt

```text
Implement Phase E steps 33-38. Facts: Q2, Q7, Q8 rows (paste). Replay rules: tech-plan Validation Notes, event ordering (paste). launchd: user agent, KeepAlive, logs to ~/Library/Logs/scriptCast/remote.log, PATH via cli::login_path; read the macos-automation-gotchas notes on launchd first. Do not load the agent; the operator does that after G-E.
```

### Verifier prompt

```text
Verify Phase E.
1. Kill the socket mid-job: replay has no duplicate or missing seq.
2. Overflow the ring (ring_events = 50 in test config): replay_gap + snapshot.
3. Restart the server mid-session: client returns to a consistent state.
4. Background the app during playback on a real device: audio continues; on foreground the socket resumes.
5. Distinct UI states for Tailscale off, identity rejected, Mac unreachable, incompatible.
6. After G-E: agent loads at login and `scriptcast-remote check` under launchd resolves the tools.
Record in STATE.md; fill plan.md § Plan Audit.
```
