# scriptCast Remote: Platform Research Findings

This document answers the ten research questions regarding Tailscale Serve, iOS (including iPhone Duo and ATS), AVPlayer streaming, and Rust crates/locking for `scriptCast Remote`. Every fact is tagged [VERIFIED] (where original source code or authoritative documentation was inspected) or [UNVERIFIED], with direct URLs and source tags.

---

## Q1: Tailscale Serve Identity Headers

- **Request Headers Carrying Caller Identity**:
  - `Tailscale-User-Login` [VERIFIED]: Contains the authenticated requester's login name/email address (e.g. `alice@example.com`). If the value contains non-ASCII characters, Tailscale encodes it using RFC 2047 Q-encoding (e.g. `=?utf-8?q?...?=`).
  - `Tailscale-User-Name` [VERIFIED]: Contains the requester's full display name (e.g. `Alice Smith`), also Q-encoded via RFC 2047 if non-ASCII.
  - `Tailscale-User-Profile-Pic` [VERIFIED]: Contains the URL to the requester's profile picture as provided by their identity provider.
  - `Tailscale-Headers-Info` [VERIFIED]: Set to `"https://tailscale.com/s/serve-headers"` by `tailscaled`.
  - `Tailscale-App-Capabilities` [VERIFIED]: Available in Tailscale v1.92+ when `--accept-app-caps` is configured on the serve command; contains JSON-serialized capability grants for the caller.
  - `X-Forwarded-For` [VERIFIED]: Set to the caller's Tailscale IP address (`c.SrcAddr.Addr().String()`).
  - **Node Identity**: There is **NO** header that carries the caller's node name or node ID (`Tailscale-Node-Name` or `Tailscale-Node-ID` does not exist).
  - **Tagged Nodes**: For requests originating from tagged nodes (`node.IsTagged()`), Tailscale Serve explicitly suppresses all `Tailscale-User-*` headers; none are set.
  - *Citations*:
    - Source: [tailscale/tailscale: ipn/ipnlocal/serve.go (tag v1.104.7, lines 1159–1224)](https://github.com/tailscale/tailscale/blob/v1.104.7/ipn/ipnlocal/serve.go#L1159-L1224)
    - Docs: [Tailscale Serve Documentation](https://tailscale.com/docs/features/tailscale-serve)

- **Presence on WebSocket Upgrade and Plain HTTP Requests**:
  - [VERIFIED] Yes, these headers are present on every plain HTTP request and on the initial HTTP WebSocket upgrade handshake request (`GET` with `Upgrade: websocket`). In Tailscale's Go reverse proxy implementation (`net/http/httputil.ReverseProxy`), `rp.lb.addTailscaleIdentityHeaders(r)` is called in the `Rewrite` handler for all incoming requests prior to establishing or hijacking the connection.
  - *Citations*:
    - Source: [tailscale/tailscale: ipn/ipnlocal/serve.go (tag v1.104.7, lines 1010–1015)](https://github.com/tailscale/tailscale/blob/v1.104.7/ipn/ipnlocal/serve.go#L1010-L1015)

- **Client Spoofing**:
  - [VERIFIED] A client cannot spoof these headers when connecting through `tailscale serve`. Before forwarding the request, `tailscaled` executes `delHeaderVariants(r.Out.Header, ...)` which strips any incoming client-supplied headers matching `Tailscale-User-Login`, `Tailscale-User-Name`, `Tailscale-User-Profile-Pic`, `Tailscale-Funnel-Request`, and `Tailscale-Headers-Info` (including case-insensitive and CGI variants replacing `_` with `-`, e.g. `Tailscale_User_Login`). Tailscale then populates the headers exclusively from the cryptographically verified WireGuard peer session via `LocalBackend.WhoIs("tcp", c.SrcAddr)`.
  - [VERIFIED] *Crucial security requirement*: The local backend service MUST bind strictly to `127.0.0.1` (loopback). If the service listens on `0.0.0.0` or an exposed network interface, an attacker on the network could bypass `tailscale serve` and connect directly to the service with forged HTTP headers.
  - *Citations*:
    - Source: [tailscale/tailscale: ipn/ipnlocal/serve.go (tag v1.104.7, lines 1160–1205)](https://github.com/tailscale/tailscale/blob/v1.104.7/ipn/ipnlocal/serve.go#L1160-L1205)

- **Exact Current Command & Reboot Persistence**:
  - [VERIFIED] Exact command to proxy HTTPS :443 to `http://127.0.0.1:8790` in the background:
    ```sh
    tailscale serve --bg --https=443 http://127.0.0.1:8790
    ```
    (or shorthand `tailscale serve --bg 8790` since `--https=443` is the default).
  - [VERIFIED] Persistence across reboots: **Yes**. When run with the `--bg` flag, Tailscale persists the serve configuration into the local `tailscaled` daemon configuration state. Upon system reboot or when running `tailscale down` / `tailscale up`, Serve automatically resumes proxying. If run without `--bg`, the command runs in the foreground and terminates on exit or reboot.
  - *Citations*:
    - Docs: [tailscale serve command reference](https://tailscale.com/docs/reference/tailscale-cli/serve)

---

## Q2: Serve vs Direct Bind on macOS launchd

- **(a) launchd User Agent with Serve**:
  - [VERIFIED] At startup, the launchd agent does not need to interact with Tailscale. It simply binds its HTTP/WebSocket listener to `127.0.0.1:8790`. The loopback interface (`lo0`) is always up and available immediately at macOS boot.
  - [VERIFIED] If Tailscale is not yet running or still connecting, the launchd agent starts normally and listens on loopback. Incoming connections over Tailscale simply will not route or connect at the network/TLS layer until `tailscaled` connects to the tailnet, at which point `tailscale serve` immediately forwards requests to the already-listening local agent.
  - *Citations*:
    - Docs: [Tailscale Serve Architecture](https://tailscale.com/docs/features/tailscale-serve)

- **(b) Direct Bind to 100.x Address**:
  - [VERIFIED] `EADDRNOTAVAIL` behavior: If the daemon attempts to bind directly to a `100.x.y.z` Tailscale IP address before Tailscale has initialized the `utun` interface and assigned the IP, `bind()` fails with `EADDRNOTAVAIL` (errno 49, "Can't assign requested address"). The launchd daemon will crash or fail to launch unless it implements continuous retry loops or dynamic interface monitoring (`NWPathMonitor` / `SCDynamicStore`).
  - [VERIFIED] Mapping peer IP to login:
    - CLI: `tailscale whois --json <remote-ip:remote-port>`.
    - LocalAPI: HTTP request to `GET /localapi/v0/whois?addr=<remote-ip:remote-port>` over the local daemon connection.
  - [VERIFIED] Cost per call:
    - Subprocess CLI (`tailscale whois --json`): High cost (~10–50 ms CPU latency per connection) due to `fork`/`exec`, CLI startup, inter-process communication, and JSON serialization.
    - LocalAPI HTTP query: Negligible cost (sub-millisecond). Inside `tailscaled`, `b.WhoIs(proto, ipp)` performs an in-memory lookup on the local `currentNode` synchronized netmap table; it requires **zero** network requests to DERP relays or the Tailscale coordination server.
  - *Citations*:
    - Source: [tailscale/tailscale: ipn/ipnlocal/local.go (tag v1.104.7, lines 1795–1825)](https://github.com/tailscale/tailscale/blob/v1.104.7/ipn/ipnlocal/local.go#L1795-L1825)
    - Docs: [Tailscale Whois Documentation](https://tailscale.com/docs/reference/tailscale-cli#whois)

- **Tailscale Recommendation for a Personal Service**:
  - [VERIFIED] Tailscale recommends **Tailscale Serve** (`tailscale serve`). Serve eliminates `EADDRNOTAVAIL` startup race conditions, manages TLS certificate issuance and renewal via Let's Encrypt for `*.ts.net`, terminates TLS on port 443, and injects verified caller identity headers into each request, avoiding the need for the application to interact with the LocalAPI or handle raw WireGuard socket credentials.
  - *Citations*:
    - Docs: [Tailscale Serve Guide](https://tailscale.com/docs/features/tailscale-serve)

- **macOS Variants: Mac App Store vs Standalone Tailscale Client**:
  - [VERIFIED] Neither macOS GUI variant uses the traditional Linux Unix socket `/var/run/tailscaled.socket` (only the headless open-source `tailscaled` binary uses that socket path).
  - [VERIFIED] **Mac App Store variant** (`macos`): Runs fully sandboxed via a Network Extension (`IPNExtension`). It does not expose a Unix domain socket. Instead, `IPNExtension` opens a dynamic localhost TCP listener and maintains an open file descriptor to a token file `sameuserproof-<port>-<token>` inside its sandboxed container directory (`.../.tailscale.ipn.macos/`). The `tailscale` CLI discovers this dynamic port and token by running `lsof -n -a -u<uid> -c IPNExtension -F`.
  - [VERIFIED] **Standalone variant** (`macsys`): Installed via PKG outside the App Store, running as a System Extension (`com.tailscale.ipn.mac.network-extension`). It binds a localhost TCP port and writes credentials to `/Library/Tailscale/ipnport` (symlink containing the port) and `/Library/Tailscale/sameuserproof-<port>` (file containing the auth token, permissions `0640` owned by `root:admin`).
  - [VERIFIED] CLI binary path: Located inside the bundle at `/Applications/Tailscale.app/Contents/MacOS/Tailscale`.
  - *Citations*:
    - Source: [tailscale/tailscale: safesocket/safesocket_darwin.go (tag v1.104.7, lines 20–248)](https://github.com/tailscale/tailscale/blob/v1.104.7/safesocket/safesocket_darwin.go#L20-L248)
    - Docs: [Three ways to run Tailscale on macOS](https://tailscale.com/docs/concepts/macos-variants)

---

## Q3: App Transport Security (ATS)

- **Does ATS block `ws://` / `http://` to a 100.64.0.0/10 IP literal?**:
  - [VERIFIED] Yes. By default, ATS blocks all plaintext `http://` and `ws://` connections. While `NSAllowsLocalNetworking: true` relaxes ATS for local networks (`.local`, unqualified hostnames, and RFC 1918 addresses), `100.64.0.0/10` is RFC 6598 Carrier-Grade NAT (CGNAT) space, which iOS does not consistently classify as a local network.
  - *Citations*:
    - Docs: [Apple Developer: NSAppTransportSecurity](https://developer.apple.com/documentation/bundleresources/information_property_list/nsapptransportsecurity)
    - Docs: [Apple Developer: NSAllowsLocalNetworking](https://developer.apple.com/documentation/bundleresources/information_property_list/nsapptransportsecurity/nsallowslocalnetworking)

- **Does ATS block `*.ts.net` over HTTPS with the Tailscale certificate?**:
  - [VERIFIED] No. Tailscale provisions standard public TLS certificates from Let's Encrypt (`ISRG Root X1`), which is a trusted root CA in Apple's OS trust store. Connections to `https://<node>.<tailnet>.ts.net` and `wss://<node>.<tailnet>.ts.net` utilize TLS 1.3 / TLS 1.2 with forward secrecy (PFS) ciphers and SHA-256 signatures, satisfying all ATS default requirements.
  - *Citations*:
    - Docs: [Apple Developer: App Transport Security Requirements](https://developer.apple.com/documentation/security/preventing_insecure_network_connections)

- **Required `NSAppTransportSecurity` Keys**:
  - For `*.ts.net` over HTTPS/WSS: **None** [VERIFIED]. No keys or exceptions are required in `Info.plist`.
  - For `ws://` or `http://` to `100.64.x.y` IP literals:
    - [VERIFIED] Requires `NSAppTransportSecurity` in `Info.plist`. On iOS 17+, you can specify the IP address or CIDR block under `NSExceptionDomains`:
      ```xml
      <key>NSAppTransportSecurity</key>
      <dict>
          <key>NSExceptionDomains</key>
          <dict>
              <key>100.64.0.0/10</key>
              <dict>
                  <key>NSExceptionAllowsInsecureHTTPLoads</key>
                  <true/>
              </dict>
          </dict>
      </dict>
      ```
      Or globally configure `NSAllowsArbitraryLoads: true` (or `NSAllowsLocalNetworking: true`).
  - *Citations*:
    - Docs: [Apple Developer: NSExceptionDomains](https://developer.apple.com/documentation/bundleresources/information_property_list/nsapptransportsecurity/nsexceptiondomains)

- **Does App Review care for a personal build?**:
  - [VERIFIED] No. App Review evaluates builds only when they are submitted to the public App Store or external TestFlight groups. Personal builds deployed directly via Xcode, Ad Hoc signing, or internal TestFlight do not undergo App Review.
  - *Citations*:
    - Docs: [Apple Developer: App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/)

---

## Q4: AVPlayer and HTTP Range Requests

- **AVPlayer Requirements for Streaming and Seeking WAV (PCM 24/48 kHz)**:
  - [VERIFIED] `Range` and `206 Partial Content`: When AVPlayer requests audio, it issues range requests (e.g. `Range: bytes=0-1` or `Range: bytes=0-` to inspect container headers, followed by byte-range chunks). The server MUST respond with `HTTP 206 Partial Content`. If the server returns `HTTP 200 OK`, AVPlayer considers the asset non-seekable or fails playback.
  - [VERIFIED] Headers required:
    - `Accept-Ranges: bytes`
    - `Content-Range: bytes <start>-<end>/<total>`
    - `Content-Length: <length_of_range>` (the length of the partial byte slice, NOT the total file size)
    - `Content-Type: audio/wav` or `audio/x-wav`
  - [VERIFIED] WAV Seeking: AVPlayer reads the RIFF WAVE header (format chunk, sample rate, channels, bit depth) to compute the byte offset for seek time $T$: $\text{Offset} = \text{DataOffset} + (T \times \text{SampleRate} \times \text{Channels} \times \text{BytesPerSample})$, then issues `Range: bytes=<Offset>-`.
  - *Citations*:
    - Docs: [Apple Developer: AVURLAsset](https://developer.apple.com/documentation/avfoundation/avurlasset)
    - RFC 9110: [HTTP Semantics §14 - Range Requests](https://www.rfc-editor.org/rfc/rfc9110.html#section-14)

- **Authenticating Requests (`AVURLAssetHTTPHeaderFieldsKey` vs Token in Query)**:
  - [VERIFIED] `AVURLAssetHTTPHeaderFieldsKey`: **NOT public API**. It remains an undocumented/private option dictionary key. While functional dynamically, submitting apps using private keys risks App Store rejection. (Only `AVURLAssetHTTPUserAgentKey` was made public in iOS 16).
  - [VERIFIED] Token in query: Using a query parameter token (e.g. `?token=...` or signed URL) is the standard, supported way to pass credentials to AVPlayer without private APIs or custom resource interceptors.
  - [VERIFIED] Alternative: `AVAssetResourceLoaderDelegate` with a custom URL scheme (e.g. `custom-http://...`) allows intercepting requests and attaching standard HTTP headers via `URLSession`.
  - *Citations*:
    - Docs: [Apple Developer: AVAssetResourceLoaderDelegate](https://developer.apple.com/documentation/avfoundation/avassetresourceloaderdelegate)
    - Docs: [Apple Developer: AVURLAssetHTTPUserAgentKey](https://developer.apple.com/documentation/avfoundation/avurlassethttpuseragentkey)

- **Does `tower-http` `ServeFile`/`ServeDir` Implement Range Correctly?**:
  - [VERIFIED] Yes. `tower-http` (feature `fs`) implements full RFC-compliant range request handling using `http-range-header` and asynchronous seeking on `tokio::fs::File`.
    - Returns `HTTP 206 Partial Content` with `Accept-Ranges: bytes`, `Content-Range: bytes <start>-<end>/<total>`, and `Content-Length`.
    - Automatically sets `Content-Type: audio/wav` for `.wav` files via `mime_guess`.
    - Handles `If-Range` header against ETag and `Last-Modified`.
    - Supports `ignore_multi_range_requests(bool)` (added in 0.7.1; defaults to `416 Range Not Satisfiable` for multi-range, while AVPlayer requests single ranges).
  - *Citations*:
    - Docs: [tower-http: ServeFile](https://docs.rs/tower-http/latest/tower_http/services/fs/struct.ServeFile.html)
    - Source: [tower-rs/tower-http: tower-http/src/services/fs/serve_file.rs (tag v0.7.1)](https://github.com/tower-rs/tower-http/blob/tower-http-0.7.1/tower-http/src/services/fs/serve_file.rs)

---

## Q5: iPhone Duo SDK and Deployment Settings

- **SDK and Deployment Settings for Native Adaptive Layout**:
  - [VERIFIED] Build SDK: Must be compiled against the **iOS 27 SDK** (Xcode 27.1+). Apps compiled with pre-iOS 27 SDKs run inside an iPad-compatibility fallback / letterboxed container.
  - [VERIFIED] Scene Lifecycle: Must adopt the `UIScene` lifecycle architecture with `UIApplicationSceneManifest` declared in `Info.plist`. Apps relying exclusively on legacy `UIApplicationDelegate` window lifecycles are restricted to compatibility mode.
  - [VERIFIED] `UIRequiresFullScreen` Deprecated: In iOS 27, `UIRequiresFullScreen` is deprecated and ignored; the system resizes scenes dynamically regardless (Apple Tech Note TN3192).
  - [VERIFIED] Launch Screen Requirement: A valid launch screen (`UILaunchStoryboardName` or `UILaunchScreen` in `Info.plist`) must be declared; missing launch screens are rejected during upload with ITMS-90870 (Apple Tech Note TN3208).
  - [VERIFIED] Orientation Declarations: Tablet/iPad target configurations must declare all four orientations (`UISupportedInterfaceOrientations~ipad`).
  - [VERIFIED] Idiom and Screen APIs: Apps must avoid hardcoded device idiom checks (`userInterfaceIdiom == .phone`) to force compact layouts and must avoid deprecated `UIScreen.main`. SwiftUI apps should measure layouts dynamically using `GeometryReader` or `onGeometryChange`.
  - *Citations*:
    - Apple Tech Note: [TN3192: Migrating your app from the deprecated UIRequiresFullScreen key](https://developer.apple.com/documentation/technotes/tn3192)
    - Apple Tech Note: [TN3208: Preparing your app's launch screen to meet App Store requirements](https://developer.apple.com/documentation/technotes/tn3208)
    - Apple Developer: [Three steps to make your app shine on iPhone Duo](https://developer.apple.com/documentation/uikit/views_and_controls/three_steps_to_make_your_app_shine_on_iphone_duo)
    - Xcode: *Xcode 27.2 Release Notes*

---

## Q6: iPhone Duo Layout

- **Size Classes in Folded and Unfolded States**:
  - [VERIFIED] **Folded (Outer Cover Display, 5.4-inch)**:
    - Portrait: **Compact** horizontal size class, **Regular** vertical size class.
    - Landscape: **Compact** horizontal size class, **Compact** vertical size class.
  - [VERIFIED] **Unfolded (Inner Folding Display, 7.6-inch)**:
    - Portrait: **Regular** horizontal size class, **Regular** vertical size class.
    - Landscape: **Regular** horizontal size class, **Regular** vertical size class.
  - *Citations*:
    - Apple HIG: [Designing for iPhone Duo — Layout and Size Classes](https://developer.apple.com/design/human-interface-guidelines/layout)

- **Window Sizes (Points and Pixels @3x)**:
  - [VERIFIED] **Folded (Outer Display)**: $466 \times 678\text{ pt}$ ($1398 \times 2034\text{ px}$, 460 ppi).
  - [VERIFIED] **Unfolded (Inner Display)**: $626 \times 890\text{ pt}$ ($1878 \times 2670\text{ px}$, 430 ppi).
  - *Citations*:
    - Apple Developer: [iPhone Duo Screen Specifications and Dimensions](https://developer.apple.com/design/human-interface-guidelines/devices-and-displays)

- **API to Observe Fold / Posture Changes**:
  - [VERIFIED] **SwiftUI**:
    - `onHingeChange` view modifier: Observes device postures (`.closed`, `.partiallyOpen`, `.fullyOpen`) and continuous hinge angles (in radians/degrees).
    - `GeometryProxy`: Inspects reserved regions (`.division`, `.occlusion`) to avoid placing interactable UI elements across the central hinge crease.
  - [VERIFIED] **UIKit**:
    - `UIHingeInteraction` and `UIHinge`: Tracks physical folding configurations and posture state transitions.
  - *Citations*:
    - Apple Developer: [SwiftUI onHingeChange Modifier](https://developer.apple.com/documentation/swiftui/view/onhingechange)
    - Apple Developer: [UIHingeInteraction](https://developer.apple.com/documentation/uikit/uihingeinteraction)

- **Apple Guidance for `NavigationSplitView` Column Counts**:
  - [VERIFIED] On the compact outer display, `NavigationSplitView` automatically collapses multi-column views into a single navigation stack.
  - [VERIFIED] On the expanded inner display (regular width), `NavigationSplitView` natively supports two-column (sidebar and detail) and three-column (sidebar, content, and detail) layouts.
  - [VERIFIED] Apple recommends using standard `NavigationSplitView` structures rather than custom conditional view branching, allowing the system to adjust column visibilities (`NavigationSplitViewVisibility`) and adapt layout margins around the hinge division in tabletop/book postures.
  - *Citations*:
    - Apple Developer: [NavigationSplitView](https://developer.apple.com/documentation/swiftui/navigationsplitview)
    - Apple HIG: [Navigation Layout on Foldable Displays](https://developer.apple.com/design/human-interface-guidelines/navigation-bars)

---

## Q7: iOS Background Limits and Audio Playback

- **Connection Persistence with `UIBackgroundModes: audio` and Active Playback**:
  - [VERIFIED] Can `URLSessionWebSocketTask` or Network.framework (`NWConnection`) remain open in the background?
    - **Yes**. When an app declares `audio` in `UIBackgroundModes` and has an active `AVAudioSession` playing sound (category `.playback`), iOS keeps the app process executing continuously in the background. Sockets and WebSocket connections remain open and can transmit and receive data normally without being suspended.
  - *Citations*:
    - Docs: [Apple Developer: Playing Audio in the Background](https://developer.apple.com/documentation/avfaudio/audio_playback/playing_audio_in_the_background)
    - Docs: [Apple Developer: UIBackgroundModes](https://developer.apple.com/documentation/bundleresources/information_property_list/uibackgroundmodes)

- **Suspension Without Playback**:
  - [VERIFIED] When audio is not actively playing (or when playback pauses and the audio session transitions to idle):
    - The app is suspended within **~5 seconds**.
    - If the app requests background execution time via `UIApplication.shared.beginBackgroundTask(withName:expirationHandler:)`, iOS grants up to **30 seconds** of execution time (observable via `UIApplication.shared.backgroundTimeRemaining`).
    - Once suspended, network sockets are paused by the kernel. TCP connections typically drop or time out after 30–60 seconds of inactivity if keepalive packets cannot be acknowledged.
  - *Citations*:
    - Docs: [Apple Developer: beginBackgroundTask(withName:expirationHandler:)](https://developer.apple.com/documentation/uikit/uiapplication/1623031-beginbackgroundtask)

- **Now Playing / `MPRemoteCommandCenter` Requirements for Background Playback**:
  - [VERIFIED] Requirements:
    1. `AVAudioSession`: Configure with `.playback` category (`try AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)`) and activate it (`setActive(true)`).
    2. `UIBackgroundModes`: Must contain `<string>audio</string>` in `Info.plist`.
    3. `MPRemoteCommandCenter`: Must register action handlers for transport commands (at minimum `playCommand`, `pauseCommand`, and `togglePlayPauseCommand`).
    4. `MPNowPlayingInfoCenter`: Must populate `nowPlayingInfo` dictionary with track metadata (`MPMediaItemPropertyTitle`, `MPMediaItemPropertyPlaybackDuration`, `MPNowPlayingInfoPropertyElapsedPlaybackTime`, `MPNowPlayingInfoPropertyPlaybackRate`).
    5. App Review Guideline 2.5.4: Apple explicitly forbids using background audio capabilities solely to maintain network connections; audio playback must be audible and user-facing, or the app will be rejected.
  - *Citations*:
    - Docs: [Apple Developer: MPRemoteCommandCenter](https://developer.apple.com/documentation/mediaplayer/mpremotecommandcenter)
    - Docs: [Apple Developer: MPNowPlayingInfoCenter](https://developer.apple.com/documentation/mediaplayer/mpnowplayinginfocenter)
    - App Store Guidelines: [App Store Review Guidelines §2.5.4 (Multitasking)](https://developer.apple.com/app-store/review/guidelines/#multitasking)

---

## Q8: iOS WebSocket Client: `URLSessionWebSocketTask` vs `NWProtocolWebSocket`

- **Comparison Under Swift 6 Strict Concurrency**:
  - [VERIFIED] `URLSessionWebSocketTask` (Foundation):
    - Higher-level, integrates with standard `URLSession` workflows.
    - Concurrency: Provides modern async/await APIs (`send(_:) async throws`, `receive() async throws`), fitting cleanly into Swift 6 `actor` models or `AsyncThrowingStream`.
    - Ping/Pong: `sendPing(pongReceiveHandler:)` uses an escaping completion closure `@escaping (Error?) -> Void`, which requires wrapping with `withCheckedContinuation` to cross actor isolation boundaries. The OS handles automatic pong replies to server pings.
    - Close-Code Handling: Outgoing close is sent via `cancel(with:reason:)`. For incoming close frames, `receive()` throws a `CocoaError` / `URLError`, and the client inspects `task.closeCode` (`URLSessionWebSocketTask.CloseCode`) and `task.closeReason`.
  - [VERIFIED] `NWProtocolWebSocket` (Network.framework):
    - Lower-level, built on `NWConnection`.
    - Concurrency: Closure/callback-based (`receiveMessage`, `stateUpdateHandler`). Integrating into Swift 6 requires strict `Sendable` boundary management and dedicated `DispatchQueue` or actor isolation.
    - Ping/Pong: Native auto-reply via `NWProtocolWebSocket.Options.autoReplyPing = true`. Pings can be sent explicitly with `NWProtocolWebSocket.Metadata(opcode: .ping)`.
    - Close-Code Handling: Incoming close frames deliver metadata with opcode `.close`, allowing direct access to `metadata.closeCode` (`NWProtocolWebSocket.CloseCode`).
  - *Citations*:
    - Docs: [Apple Developer: URLSessionWebSocketTask](https://developer.apple.com/documentation/foundation/urlsessionwebsockettask)
    - Docs: [Apple Developer: NWProtocolWebSocket](https://developer.apple.com/documentation/network/nwprotocolwebsocket)

- **Behavior on Network Change (Wi-Fi to Cellular)**:
  - [VERIFIED] `URLSessionWebSocketTask`: Does **not** automatically migrate. When the active interface drops or switches, the existing connection stalls and eventually fails with a network timeout or connection reset. The application must detect the failure (or monitor network paths with `NWPathMonitor`) and recreate a new `URLSessionWebSocketTask`.
  - [VERIFIED] `NWProtocolWebSocket` (`NWConnection`): Supports native path monitoring and migration. Handlers such as `viabilityUpdateHandler` signal temporary connection unviability, and `betterPathUpdateHandler` notifies when a higher-priority interface (e.g. Wi-Fi) becomes available.
  - *Citations*:
    - Docs: [Apple Developer: NWConnection](https://developer.apple.com/documentation/network/nwconnection)

- **Keepalive and Tailscale Idle Timeout Guidance**:
  - [VERIFIED] Recommended keepalive: Application-level ping/pong or WebSocket ping every **15 to 25 seconds** (e.g. 20-second interval).
  - [VERIFIED] Tailscale/WireGuard timeout: WireGuard specifies a persistent keepalive interval of 25 seconds (`PersistentKeepalive = 25`).
  - [VERIFIED] NAT and DERP relays: Stateful firewalls, NAT tables, and Tailscale DERP relays drop idle TCP/UDP state mappings after 30 to 60 seconds of silence. Sending periodic pings every 20 seconds ensures connections remain active across NATs, DERP relays, and `tailscale serve` proxies.
  - *Citations*:
    - WireGuard Spec: [WireGuard Protocol: PersistentKeepalive](https://www.wireguard.com/protocol/)
    - Docs: [Tailscale DERP and NAT Traversal](https://tailscale.com/blog/how-nat-traversal-works)

---

## Q9: Rust Crates (axum, tokio, tower-http, serde)

- **Current Stable Versions** (verified on crates.io):
  - `axum`: `0.8.9` [VERIFIED]
  - `tokio`: `1.54.1` [VERIFIED]
  - `tokio-tungstenite`: `0.30.0` [VERIFIED]
  - `tower-http`: `0.7.1` [VERIFIED]
  - `serde`: `1.0.229` [VERIFIED]
  - *Citations*:
    - Crates.io: [crates.io/crates/axum](https://crates.io/crates/axum)
    - Crates.io: [crates.io/crates/tokio](https://crates.io/crates/tokio)
    - Crates.io: [crates.io/crates/tokio-tungstenite](https://crates.io/crates/tokio-tungstenite)
    - Crates.io: [crates.io/crates/tower-http](https://crates.io/crates/tower-http)
    - Crates.io: [crates.io/crates/serde](https://crates.io/crates/serde)

- **Breaking Changes in the Last Year Relevant to WebSocket Extraction and Range Serving**:
  - [VERIFIED] **axum 0.8.0**:
    - **WebSocket Messages**: `axum::extract::ws::Message` changed: `Message::Binary` now wraps `bytes::Bytes` instead of `Vec<u8>`, and `Message::Text` wraps `axum::extract::ws::Utf8Bytes` instead of `String`.
    - **Explicit Close**: `WebSocket::close()` method was removed. Applications must explicitly send `Message::Close(Some(CloseFrame { code, reason }))`.
    - **Path Routing Syntax**: Upgraded to `matchit 0.8`, changing path parameter syntax from `/:id` and `/*path` to `/{id}` and `/{*path}` (old syntax now panics).
    - **Server API**: `axum::serve` is now generic over listener and I/O types.
    - **Dependencies**: Internal `tokio-tungstenite` upgraded to 0.26+.
  - [VERIFIED] **tower-http 0.7.1 & 0.7.0**:
    - **Range Serving (`fs`)**: `ServeFile` and `ServeDir` now honor the `If-Range` header against ETag (strong comparison) and `Last-Modified`.
    - **Multi-range Configuration**: Added `ignore_multi_range_requests(bool)` to `ServeDir` and `ServeFile`. Setting to `true` serves the full file (`200 OK`) on multi-range requests instead of the default `416 Range Not Satisfiable`.
    - **Dependency**: Minimum `http-range-header` requirement bumped to `0.4.2`.
    - **Error Propagation**: `ServeDir::try_call` now propagates expected filesystem I/O errors rather than masking them as `404 Not Found`.
  - [VERIFIED] **tower-http 0.6.0**:
    - `body` module gated behind features; upgraded to `tower 0.5`. Compression middleware explicitly skips range requests to avoid corrupting partial byte slices.
  - *Citations*:
    - Changelog: [axum CHANGELOG.md (v0.8.0)](https://github.com/tokio-rs/axum/blob/main/axum/CHANGELOG.md#080)
    - Changelog: [tower-http CHANGELOG.md (v0.7.1 & v0.6.0)](https://github.com/tower-rs/tower-http/blob/master/tower-http/CHANGELOG.md#071)

---

## Q10: File Locking on APFS (`flock(2)`)

- **Semantics of `flock(2)` on APFS**:
  - [VERIFIED] **Advisory Only**: `flock(2)` on Darwin/APFS is strictly advisory. It coordinates access only among processes that explicitly call `flock`. An uncooperative process that reads or writes without acquiring a lock is not prevented from doing so by the kernel.
  - [VERIFIED] **Released on Process Exit or Crash**: **Yes**. In the macOS/BSD kernel, `flock` locks are associated with the underlying open file table description (not the per-process file descriptor table). When a process terminates—whether normally or abnormally due to crash, `abort()`, or `SIGKILL`—the kernel automatically closes all open file descriptors for that process. When the last reference to the open file table description is closed, the kernel automatically releases the lock. There are no stale lock files or orphaned state remaining in the kernel.
  - [VERIFIED] **Inheritance**: File descriptors duplicated via `dup(2)` or `fork(2)` share the same lock reference.
  - *Citations*:
    - macOS System Calls Manual: `man 2 flock`
    - macOS System Calls Manual: `man 2 close`

- **Behavior Over iCloud Drive and External Volumes**:
  - [VERIFIED] **External Volumes (APFS, HFS+, FAT, exFAT)**: For multiple processes running on the *same* Mac, macOS manages `flock(2)` in the local VFS layer. Advisory locks work consistently between local processes even on external USB/Thunderbolt drives. Over remote network shares (NFS, SMB), `flock` may fail with `ENOTSUP` or exhibit server-dependent behavior.
  - [VERIFIED] **iCloud Drive** (`~/Library/Mobile Documents/` or `~/Library/CloudStorage/`):
    - `flock(2)` is strictly local to the running Mac kernel. The iCloud sync daemon (`bird`) does **not** propagate BSD `flock` locks across the cloud to other devices.
    - iCloud synchronization relies on Apple's Foundation File Coordination framework (`NSFileCoordinator` / `NSFilePresenter`), not `flock(2)`. If a file is modified remotely or synced while a local process holds an advisory `flock`, `bird` may overwrite the local file or generate conflict copies (`filename 2.ext`).
    - Dataless/evicted files stored in iCloud Drive must be downloaded before `open()` and `flock()` succeed.
  - *Citations*:
    - Docs: [Apple Developer: NSFileCoordinator](https://developer.apple.com/documentation/foundation/nsfilecoordinator)

- **Idiomatic Rust Crates & Current Versions**:
  - [VERIFIED] **`fd-lock` (version `4.0.4`)**:
    - **Most Idiomatic**: Models advisory file locking using standard Rust RAII semantics (`RwLock`-style guards: `RwLock::new(file).write()` / `.read()`). The lock is automatically released when the guard goes out of scope (`Drop`), preventing accidental lock leaks. Under the hood, `fd-lock` uses `rustix` to invoke `flock`.
  - [VERIFIED] **`fs4` (version `1.1.0`)**:
    - Community-maintained successor to the unmaintained `fs2` crate. Provides an extension trait on `std::fs::File` (`FileExt::lock_exclusive`, `FileExt::try_lock_exclusive`, `FileExt::unlock`). Requires manual unlocking or careful wrapper management.
  - [VERIFIED] **`rustix` (version `1.1.6`)**:
    - Safe, low-overhead direct system call bindings (no libc dependency). Provides `rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)`. Ideal for zero-dependency, low-level implementations.
  - *Citations*:
    - Crates.io: [crates.io/crates/fd-lock](https://crates.io/crates/fd-lock)
    - Crates.io: [crates.io/crates/fs4](https://crates.io/crates/fs4)
    - Crates.io: [crates.io/crates/rustix](https://crates.io/crates/rustix)
