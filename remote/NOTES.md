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
