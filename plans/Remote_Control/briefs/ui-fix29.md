# UI fix round 29

No git, no simctl; log `apple/ScriptCastRemote/logs/ui-fix29-build.log`. Images in this folder: `ui-fix29-31.webp` (Pairing), `ui-fix29-32.webp` (Duo folded list), `ui-fix29-33.webp` (closed-landscape tent viewer), `ui-fix29-34.webp` (the Duplex reference), and `ui-fix29-dismiss-15fps.png` (the dismiss animation at 15 fps; the zoom back starts in row 3).

## 1. Bring back the in-app QR scanner (Pairing → Scan QR)
The Scan QR tab now shows only "paste the pairing URL" text. The camera scanner was lost during the Light-mode and camera work. Restore a live camera QR scanner in the Scan QR tab:
- `AVCaptureSession` with `AVCaptureMetadataOutput` set to `.qr`, and a full-width preview with rounded corners;
- on a successful scan, parse the payload with the existing `PairingPayload` code and connect;
- keep "Paste from Clipboard" as a fallback button under the preview.

It must not depend on the Light-mode code; it is its own small scanner view. `NSCameraUsageDescription` must cover both uses: "scriptCast uses the camera to scan the pairing QR code, and in tent mode to light the inner screen. Nothing is recorded." The Show QR tab is unchanged. This applies on Duo and iPad.

## 2. Duo folded portrait: turn cards match the player's width
The turn cards are narrower than the bottom player. Push the cards out so their left and right edges line up with the player: about 8 pt side insets, ending at the system bar's safe edge.

## 3. Closed-landscape tent viewer: bar contents
- Remove the list (`list.bullet`) button from the tent viewer's bar.
- The transport group becomes **previous turn, −15, play/pause, +15, next turn**. Today it is only play and +15.

## 4. Dismiss animation: the bottom arrives later than the top
In the 15 fps frames, closing the expanded player shrinks it into the mini player, but its top edge lands first and the bottom lags, then the mini player's contents pop in.
- The `matchedTransitionSource` must cover the mini player's **whole** glass shape, including the part that extends into the bottom safe area, and use the same clip shape: `.matchedTransitionSource(id:in:) { $0.clipShape(<player shape>) }`.
- The mini player must not re-layout or swap content when the cover dismisses: no conditional views keyed on presentation state.

## 5. Tent: the same backdrop as the Duplex app, in this app's colours
The operator wants tent mode to look exactly like Duplex's read-aloud screen (`ui-fix29-34.webp`): a heavily Gaussian-blurred, audio-driven FFT glow behind a translucent glass panel that holds the transcript (past lines dimmed, the current line bright, the current word highlighted).
- Port the look from `/Users/emmanuel/Dev/Tools/duplex/Duplex/Sources/DuplexUI/Components/ReadAloudBackdrop.swift` and `SpectrogramView.swift`. Read them; do not import or modify them. Match their blur radius, the glow composition and the panel treatment.
- Swap Duplex's magenta and purple palette for this app's: accent blue, deep navy canvas, and the tint colour from `Design.swift`.
- Feed it from this app's per-turn FFT (`TurnWaveform` / SpectrogramBackdrop data, which already exists).
- Use it for the tent viewer (cover display) background, with the turn text in the glass panel. The expanded player keeps its current look unless both are trivially the same component.

Acceptance: `** BUILD SUCCEEDED **`, all tests pass, report item → change, and name the Duplex values you copied (blur radius, opacities).
