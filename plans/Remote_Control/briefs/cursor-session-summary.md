# Remote Control UI — session handoff (post Round 31)

Fresh session: read the next `ui-fixN.md`, do exactly that. Last done: **Round 31** (Settings inline PairingPanel). Next: `ui-fix32.md` if present.

## Owned files (`apple/ScriptCastRemote/Sources/`)

| File | Role |
|---|---|
| `Views/PairingView.swift` | `PairingPanel` shared UI; `PairingView` sheet chrome |
| `Views/PairingQRScanner.swift` | `isActive` start/stop for Scan tab lifecycle |
| `Views/SettingsView.swift` | Inline `PairingPanel(embedsInForm: true)` in Device Pairing |

Build: `apple/ScriptCastRemote/logs/ui-fixN-build.log`. Acceptance: `ui-fixN.out.log`.

## Brief rules

1. No git. 2. No simctl. 3. Scope = brief.  
4. Build log. 5. Acceptance + out.log.  
6. Screenshots via sips→png / Read when present.  
7. `DEVELOPER_DIR=/Applications/Xcode-27.2-beta.app/Contents/Developer`; Duo sim `770BD3C7-BC59-4AD2-B70D-8F4347DE69F1`.
