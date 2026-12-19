# UI fix round 31: Settings, pairing inline instead of a plain-looking row

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix31-build.log`. Screenshot: `ui-fix31-settings.webp`.

The Settings "Device Pairing" section shows "Pair Device (QR Code / URL)" in plain ink text with no chevron, so it reads as static mock text. It does open `PairingView` as a sheet, but the operator expects the real pairing UI here.

- Replace the button row with the real pairing content **inline** in the Settings section:
  - the Show QR / Scan QR segmented control;
  - Show QR: the QR code for this connection plus its URL, with a copy button;
  - Scan QR: the live scanner from round 29, and Paste from Clipboard.
- Factor the content out of `PairingView` into a reusable `PairingPanel` view, so that the sheet (opened from the toolbar QR button) and Settings share one implementation. Do not duplicate it.
- Start the camera only while the Scan tab is visible in Settings, and stop it when you scroll away or leave Settings (`onDisappear`).
- Keep the footnote "Transfer connection to your iPad or iPhone Duo." under it.
- Apply this on Duo and iPad.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report the changes.
