# Phase B — scriptCast Remote read-only iPad and iPhone Duo app

## PROHIBITIONS
- Do NOT run `git`. Do not commit.
- Work only under `apple/ScriptCastRemote/`. Do not edit `remote/`, `ui/`, Python, or `plans/`.
- Do not boot simulators or install on a device. Build only. The orchestrator runs the simulators.
- Do not add `NSAppTransportSecurity` keys. Do not use private API, including `AVURLAssetHTTPHeaderFieldsKey`.
- Do not branch on device model strings (`iPhone Duo`, `iPad`). Layout follows the width the system gives you.
- Redirect `xcodebuild` output to `apple/ScriptCastRemote/logs/` and read only the tail. Finish the build before you report.

## What this is
A SwiftUI app that speaks protocol 1 to `scriptcast-remote`. The contract is the JSON files in `remote/protocol/fixtures/`. Decode those files from their existing path in tests. Do not copy them.

Envelope: `{"type","id"?,"seq"?,"body"}`. Client requests set `id`. Server replies echo `id`. Events would carry `seq` (none in this phase). `hello` body is `{protocol, app_version, device}`. `welcome` body is `{protocol, server_version, capabilities, session_id, audio_token}`. `episodes` lists `{episode_id, title, turn_count, total_ms, rendered_at, verification: {passed, failed, not_verified, missing_audio}}`. `episode` adds `speakers: [{id, name}]`. `turn_page.turns[]` is `{index, id, speaker, start_ms, end_ms, text, verification}` where verification is `passed`, `failed`, `not_verified`, or `missing_audio`. There is no edited flag yet. Do not invent one.

`incompatible` body is `{min, max}`. `error` body is `{code, message}`.

## App
`apple/ScriptCastRemote/`, one universal iPhone + iPad app, Swift 6, built with the iOS 27 SDK already on this Mac. SwiftUI `App` lifecycle (`UIApplicationSceneManifest` comes from that). `UILaunchScreen` in Info.plist. `CODE_SIGNING_ALLOWED = NO` so a simulator build does not need a team. `TARGETED_DEVICE_FAMILY = 1,2`.

Sources:
- `Sources/Protocol/Messages.swift` — Codable mirror. `type` maps to a Swift name that is not the keyword `Type`.
- `Sources/Net/RemoteClient.swift` — an actor. Connect with `NWConnection` and `NWProtocolWebSocket.Options` with `autoReplyPing = true`. Send `hello` with `protocol: 1`. Match replies by `id`. Expose connection state. A settings field stores the endpoint (default `wss://host.ts.net/v1/ws`). Derive the audio URL by switching that endpoint to `https` and replacing `/v1/ws` with `/v1/episodes/{id}/turns/{index}/audio?t={audio_token}`.
- `Sources/Audio/TurnPlayer.swift` — `AVPlayer`. Play, pause, next, previous, auto-advance. Hardware keyboard: Space toggles play, Up and Down move the selection, when a hardware keyboard is present.
- Views: `EpisodeList`, `TurnTable` (speaker, text, duration, verification badge, search, speaker filter), `SelectedTurn`, and a settings screen. `NavigationSplitView`: three columns when the width is regular and wide enough for sidebar, content, and detail; two when it is regular but narrower; one stacked column when the horizontal size class is compact. Use the size class and a width threshold, not a device check.
- Font: register `ui/assets/fonts/OpenDyslexic3-Regular.ttf` and `OpenDyslexic3-Bold.ttf` and use them as the app font. They are SIL OFL, already noted in `ACKNOWLEDGEMENTS.md`. Support Dynamic Type by scaling that face. VoiceOver labels on each row (speaker, text, verification) and on the badges.

Tests: `Tests/ProtocolFixtureTests.swift` decodes every `remote/protocol/fixtures/*.json` by a path relative to the source file (`../../../remote/protocol/fixtures`). Fail if the directory is missing or empty.

Build, and leave the log:

```sh
xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj -scheme ScriptCastRemote -destination 'generic/platform=iOS Simulator' -derivedDataPath apple/ScriptCastRemote/DerivedData CODE_SIGNING_ALLOWED=NO build > apple/ScriptCastRemote/logs/build.log 2>&1
```

Write `apple/ScriptCastRemote/NOTES.md` with the `** BUILD **` line. Do not start Phase C.
