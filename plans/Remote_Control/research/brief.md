# Research brief: scriptCast Remote — Tailscale, iOS and Rust platform facts

## PROHIBITIONS (read first)
- Do NOT run `git` in any form.
- Do NOT write, edit, or delete any file EXCEPT `plans/Remote_Control/research/findings.md` (relative to the current working directory).
- Do NOT install packages, build code, or connect to any device or network service other than reading public web pages.

## Context
A Rust daemon on a Mac (`scriptcast-remote`, axum + tokio) exposes a JSON WebSocket and HTTP range downloads (WAV audio, PNG stills) over the operator's own Tailscale tailnet. A SwiftUI app on iPadOS and on the iPhone Duo is the only client. Only the operator's own Tailscale login may connect. The daemon runs as a launchd user agent.

## Output contract
Write `plans/Remote_Control/research/findings.md`, one `## Qn` heading per question. Cite a URL for every fact (file path + tag/commit for source code). Tag each fact VERIFIED (you opened the source) or UNVERIFIED. Never invent a header name, API name, version or limit — write UNKNOWN. Accuracy over length.

## Questions

Q1. Tailscale Serve identity. When a local HTTP service is published with `tailscale serve`, which request headers carry the caller's identity (login name, display name, node), are they present on WebSocket upgrade requests and on every plain HTTP request, and can a client spoof them? Give the exact current `tailscale serve` command for proxying HTTPS :443 to `http://127.0.0.1:8790` in the background, and whether it persists across reboots. Cite Tailscale docs/source.

Q2. Serve vs direct bind. For a launchd user agent on macOS: (a) with Serve, does the agent need to do anything at start, and what happens if Tailscale is not yet up; (b) with a direct bind to the 100.x address, the `EADDRNOTAVAIL` behaviour and the LocalAPI or `tailscale whois --json` way to map a peer IP to a login, and its cost per call. Which does Tailscale recommend for a personal service? Note the Mac App Store vs standalone Tailscale client difference for the CLI and LocalAPI socket path on macOS.

Q3. App Transport Security. Does ATS block `ws://` / `http://` to a 100.64.0.0/10 IP literal, and to a `*.ts.net` name over HTTPS with the Tailscale-issued certificate? Which `NSAppTransportSecurity` keys (if any) are needed for each case, and does App Review care for a personal build? Cite Apple docs.

Q4. AVPlayer and HTTP Range. Requirements for AVPlayer to stream and seek a WAV (PCM, 24/48 kHz) from a custom HTTP server: Range/206 behaviour, `Content-Type`, `Accept-Ranges`, `Content-Length`. How to authenticate those requests (custom headers via `AVURLAssetHTTPHeaderFieldsKey` — is it public API now? — vs a token in the query). Does `tower-http` `ServeFile`/`ServeDir` implement Range correctly for this? Cite.

Q5. iPhone Duo SDK. What SDK / deployment settings must an app use so the iPhone Duo runs it with its native adaptive layout instead of the iPad-compatibility fallback? Any Info.plist key, scene requirement or trait? Cite Apple docs or release notes.

Q6. iPhone Duo layout. Size classes and window sizes in folded and unfolded states, the API to observe the fold/posture change, and Apple's guidance for `NavigationSplitView` column counts on it. Cite Apple HIG/docs.

Q7. iOS background limits. With `UIBackgroundModes: audio` and active playback, can a `URLSessionWebSocketTask` (or Network.framework) connection stay open in the background, or is it suspended? Without playback, how long before suspension? Now Playing / `MPRemoteCommandCenter` requirements for background playback. Cite Apple docs.

Q8. iOS WebSocket client. `URLSessionWebSocketTask` vs Network.framework `NWProtocolWebSocket` for a long-lived control socket under Swift 6 strict concurrency: ping/pong support, close-code handling, behaviour on network change (Wi-Fi to cellular), and recommended keepalive. Any Tailscale-specific idle-timeout guidance. Cite.

Q9. Rust crates. Current stable versions of `axum`, `tokio`, `tokio-tungstenite` (or axum's built-in WS), `tower-http`, and `serde`; any breaking changes in the last year relevant to WebSocket upgrade extraction and Range serving. Cite crates.io / changelogs.

Q10. File locking. Semantics of `flock(2)` on APFS between two processes of the same user (a Rust daemon and a Rust GUI app): advisory only, released on process exit or crash, behaviour over iCloud Drive or external volumes. The idiomatic Rust crate (`fs4`, `fd-lock`, or `rustix`) and its current version. Cite.
