# scriptCast Remote Phase 0 notes

## Runs

- `ui`: `CARGO_HOME=/Users/emmanuel/Dev/Tools/scriptCast-w-remote-p0/.cargo-home cargo test --offline` — passed (see `logs/ui-test.log`; runner presets: 10 passed).
- iOS build was invoked with the requested generic simulator destination. Initial project setting issue was fixed; final source correction still needs a re-run (see `logs/ios-build.log`).
- Spike workspace offline test was started; see `logs/spike-test.log` for current output.

## Implementation

- Headless resolution follows `App::refresh_commands` in `ui/src/jobs.rs:423`, using `cli::resolve_with_flags` and `required_flags` rather than constructing a Python command line.
- Transport binds only IPv4 loopback and validates `Tailscale-User-Login`, including RFC 2047 Q encoding.

## Hinge API search (iOS 27.2)

- `UIHingeInteraction` exists (iOS 27.1+): `initWithUpdateHandler:(void(^)(UIHingeInteraction *, UIHingeInteractionUpdate *))updateHandler`.
- SwiftUI `onHingeChange` exists (anyAppleOS 27.1+): `nonisolated public func onHingeChange(isEnabled: Swift.Bool = true, _ action: @escaping (_ oldContext: SwiftUICore.DeviceHingeContext, _ newContext: SwiftUICore.DeviceHingeContext) -> Swift.Void) -> some SwiftUICore.View`.

## Sandbox notes

No device or simulator was booted. Xcode emitted filesystem-event warnings in this sandbox; they did not prevent build planning.
