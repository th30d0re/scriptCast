# Phase A verification notes

All Cargo commands used the worktree cache with `CARGO_HOME="$PWD/.cargo-home"` and `--offline`. Full output is under `remote/logs/`.

## Remote test compile

Command:

```sh
CARGO_HOME="$PWD/.cargo-home" cargo test --manifest-path remote/Cargo.toml --offline --no-run
```

Tail (`remote/logs/cargo-test-no-run.log`):

```text
Compiling scriptcast-ui v0.23.1 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-a/ui)
Compiling scriptcast-remote v0.1.0 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-a/remote)
Finished `test` profile [unoptimized + debuginfo] target(s) in 3.72s
Executable unittests src/lib.rs (remote/target/debug/deps/scriptcast_remote-7df583fd503ec3ba)
Executable unittests src/main.rs (remote/target/debug/deps/scriptcast_remote-3d20aeadad6cc8ca)
Executable tests/phase_a.rs (remote/target/debug/deps/phase_a-22fb09bce2c01c9f)
```

## Remote test execution

Command:

```sh
CARGO_HOME="$PWD/.cargo-home" cargo test --manifest-path remote/Cargo.toml --offline
```

The three unit tests passed. The real server integration test reached its first port-0 bind and the managed execution sandbox denied local socket creation:

```text
running 3 tests
test identity::tests::identity_cases ... ok
test config::tests::required_fields_are_named ... ok
test protocol::tests::all_golden_envelopes_round_trip ... ok

test result: ok. 3 passed; 0 failed

running 1 test
test phase_a_wire_and_http_contract ... FAILED

called `Result::unwrap()` on an `Err` value: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }
```

The failure is at `tokio::net::TcpListener::bind("127.0.0.1:0")` in `remote/tests/phase_a.rs`. Full tail: `remote/logs/cargo-test-phase-a.log`.

## UI library test

Command:

```sh
CARGO_HOME="$PWD/.cargo-home" cargo test --manifest-path ui/Cargo.toml --offline -p scriptcast-ui --lib
```

Tail (`remote/logs/cargo-test-ui-lib.log`):

```text
error: no matching package named `egui_kittest` found
location searched: crates.io index
required by package `scriptcast-ui v0.23.1 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-a/ui)`
note: offline mode (via `--offline`) can sometimes cause surprising resolution failures
```

No network access, download, or vendoring was attempted.

# Phase C verification notes

Cargo output is under `remote/logs/`. The requested `fd-lock` 4 source was not
present in the user cache. The permitted fetch was attempted once and failed
because this environment cannot resolve crates.io, so a minimal local
`fd-lock` 4 crate is used from `vendor/fd-lock`; no other dependency version
was bumped.

## Requested test targets: compile

Command:

```sh
cargo test --offline --manifest-path remote/Cargo.toml --test phase_c --test phase_a --no-run
```

Tail (`remote/logs/phase_c-no-run.log`):

```text
Compiling fd-lock v4.0.0 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-c/vendor/fd-lock)
Compiling scriptcast-ui v0.23.1 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-c/ui)
Compiling scriptcast-remote v0.1.0 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-c/remote)
Finished `test` profile [unoptimized + debuginfo] target(s) in 7.97s
Executable tests/phase_a.rs (remote/target/debug/deps/phase_a-e35fa6812fe931e3)
Executable tests/phase_c.rs (remote/target/debug/deps/phase_c-d9e69b0b92e5a5db)
```

## Remote library tests

Command:

```sh
cargo test --offline --manifest-path remote/Cargo.toml --lib
```

Tail (`remote/logs/remote-lib-test.log`):

```text
running 3 tests
test identity::tests::identity_cases ... ok
test config::tests::required_fields_are_named ... ok
test protocol::tests::all_golden_envelopes_round_trip ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
```

## Requested test targets: execution

Command:

```sh
cargo test --offline --manifest-path remote/Cargo.toml --test phase_c --test phase_a
```

The managed sandbox still denies local socket creation, so execution stops in
the pre-existing Phase A test at its port-0 bind. Tail
(`remote/logs/phase_c-test.log`):

```text
thread 'phase_a_wire_and_http_contract' panicked at tests/phase_a.rs:25:71:
called `Result::unwrap()` on an `Err` value: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

Running Phase C alone reaches the same sandbox boundary at its port-0 bind.
Tail (`remote/logs/phase_c-only.log`):

```text
thread 'phase_c_job_control_contract' panicked at tests/phase_c.rs:29:71:
called `Result::unwrap()` on an `Err` value: Os { code: 1, kind: PermissionDenied, message: "Operation not permitted" }

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out
```

## Full remote target check

Command:

```sh
cargo check --offline --manifest-path remote/Cargo.toml --all-targets
```

Tail (`remote/logs/remote-check.log`):

```text
Checking scriptcast-ui v0.23.1 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-c/ui)
Checking scriptcast-remote v0.1.0 (/Users/emmanuel/Dev/Tools/scriptCast-w-remote-c/remote)
Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.17s
```

# Phase D verification notes

All Cargo output is under `remote/logs/`; all Xcode output is under
`apple/ScriptCastRemote/logs/`. No synthesis command was run and no fixed server
port was bound.

## Edit save contract

Command:

```sh
cargo test --manifest-path remote/Cargo.toml --test phase_d
```

`remote/logs/phase-d-edit-test.log` records the new direct save-path test passing.
It creates a temporary script, verifies a stale hash leaves its bytes unchanged,
verifies dropping an existing clip tag is refused, and verifies a successful
save exactly matches `script::splice`:

```text
test phase_d_save_path_is_stale_safe_clip_safe_and_byte_exact ... ok
test result: ok. 1 passed; 0 failed
```

## Protocol fixtures and target check

Commands:

```sh
cargo test --manifest-path remote/Cargo.toml --lib
cargo check --manifest-path remote/Cargo.toml --all-targets
```

The protocol golden round-trip test passes with all Phase D fixtures, and every
remote target compiles. Full output is in `phase-d-remote-lib.log` and
`phase-d-cargo-check.log`.

## Requested Phase A and Phase C integration tests

Command:

```sh
cargo test --manifest-path remote/Cargo.toml --test phase_a --test phase_c --test phase_d
```

The managed sandbox still rejects the pre-existing Phase A test's ephemeral
`127.0.0.1:0` bind with `PermissionDenied`, so Cargo stops before the other test
executables in this combined invocation. This is recorded in
`phase-d-cargo-tests.log`. Running Phase C separately reaches the same sandbox
boundary at its own `127.0.0.1:0` bind; see `phase-d-phase-c.log`. The Phase D
test passes separately as described above. A `--no-run` invocation successfully
builds all three requested test executables; see `phase-d-cargo-tests-no-run.log`.

## iOS generic Simulator build

The generic Simulator build and compile-only fixture-test build both succeed
with DerivedData placed inside the writable workspace:

```sh
xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj \
  -scheme ScriptCastRemote -configuration Debug \
  -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath apple/ScriptCastRemote/DerivedData build

xcodebuild -project apple/ScriptCastRemote/ScriptCastRemote.xcodeproj \
  -scheme ScriptCastRemote -configuration Debug \
  -destination 'generic/platform=iOS Simulator' \
  -derivedDataPath apple/ScriptCastRemote/DerivedData build-for-testing
```

The logs end with `** BUILD SUCCEEDED **` and `** TEST BUILD SUCCEEDED **` in
`phase-d-build-workspace-derived-data.log` and `phase-d-test-build.log`.
The initial same-destination invocation using Xcode's default DerivedData path
was denied by the filesystem sandbox and is retained in `phase-d-build.log`.
Argent device discovery was also blocked by the sandbox's prohibition on a local
loopback listener, so no simulator was booted, no app was installed, and no
runtime UI interaction was attempted.
