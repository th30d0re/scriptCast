#!/bin/sh
# Build ui/target/bundle/scriptCast.app. It does not install anything.
# macOS only offers the microphone (note dictation) to an app whose Info.plist
# says why it wants it, so a bare binary cannot dictate.
set -eu

ui=$(cd "$(dirname "$0")/.." && pwd)
cargo build --release --manifest-path "$ui/Cargo.toml" "$@"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ui/Cargo.toml" | head -1)
app="$ui/target/bundle/scriptCast.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$ui/target/release/scriptcast-ui" "$app/Contents/MacOS/scriptcast-ui"

cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDisplayName</key>
	<string>scriptCast</string>
	<key>CFBundleExecutable</key>
	<string>scriptcast-ui</string>
	<key>CFBundleIdentifier</key>
	<string>com.eocon.scriptcast-ui</string>
	<key>CFBundleName</key>
	<string>ScriptCast</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$version</string>
	<key>LSMinimumSystemVersion</key>
	<string>13.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>ScriptCast records your voice only while you dictate a note.</string>
</dict>
</plist>
EOF

# An ad-hoc signature (`-`) makes the designated requirement a hash of this exact
# build, so macOS treats every rebuild as a new app and asks for the microphone
# again. A named identity gives a requirement built from the bundle id and the
# certificate, which survives rebuilds. SCRIPTCAST_SIGN_IDENTITY overrides the
# auto-detected "Apple Development" certificate.
identity="${SCRIPTCAST_SIGN_IDENTITY:-$(security find-identity -v -p codesigning 2>/dev/null | sed -n 's/.*"\(Apple Development: [^"]*\)".*/\1/p' | head -n 1)}"
if [ -n "$identity" ]; then
	codesign --force --sign "$identity" "$app"
else
	echo "warning: no signing identity found; ad-hoc signing makes macOS re-ask for microphone access after every build" >&2
	codesign --force --sign - "$app"
fi
echo "$app"
