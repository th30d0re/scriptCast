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
