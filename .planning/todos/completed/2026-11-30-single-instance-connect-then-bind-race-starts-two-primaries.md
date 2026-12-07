---
created: 2026-11-30T05:10:00.000Z
title: "Two launches at once with no GameLib running both become the primary instance"
area: shell
severity: medium
platform: any
ready: code
files:
  - src-tauri/src/single_instance.rs
found_by: '88.3 UAT test 15 (2026-11-30): two `gamelib://launch` links fired together via the dev binary before GameLib was running.'
---

## Problem

`acquire_single_instance` (unix, `src-tauri/src/single_instance.rs:398`) is connect-first,
bind-second with no lock between the two steps:

1. `UnixStream::connect(socket_path)`: success means Secondary.
2. On any connect failure, `std::fs::remove_file(socket_path)`, then `UnixListener::bind`.

Two processes started together (two shortcuts or launch links clicked at once, or a link plus a
manual open) can both fail step 1 before either has bound. The second process's `remove_file` then
unlinks the socket the first one just bound, and its own `bind` succeeds. Both are `Primary`:
each starts its own sidecar, reaper and window over the same profile. The first instance's listener
is now unreachable, so later deep links reach only the second. If the second `bind` fails instead,
it is `PrimaryWithoutListener`, which is still a second full instance.

Observed in 88.3 UAT (2026-11-30): with no GameLib running,
`B=src-tauri/target/debug/gamelib-shell; U='gamelib://launch?appName=22000&runner=steam'; "$B" "$U" & "$B" "$U"; wait`
produced two `gamelib-shell` processes, each with its own `--gamelib-reaper` and `sidecar.js`. Both
windows were blank only because the dev binary ran outside `tauri dev`. Not caused by 88.3. The
launch funnel's single flight is per instance, so it cannot dedupe across two instances.

Risk: two sidecars writing the same stores and launch records at once, and two Steam CM sessions.
The trigger is narrow (two simultaneous cold starts), and quitting one instance works around it.

## Solution

Make acquisition atomic. For example, take an exclusive `flock` on a sibling lock file in the same
`0700` directory before the connect/remove/bind sequence, and hold it until `bind` returns; a loser
that then finds a live listener becomes Secondary. Or remove the stale socket only after a
`ConnectionRefused` re-check under the lock. Check the Windows named-pipe arm for the same window.
Keep T-34.5-G6-24's fail-open behaviour for a real bind failure.

Test: a unit test that races two `acquire_single_instance` calls on one temp socket path (a barrier
between connect and bind) and asserts exactly one `Primary`.

## Resolution (2026-12-03)

Quick task 261203-7g1. Two commits: `e144cbd11` (unix) and `bd37b90f5` (Windows).

**Unix.** `acquire_single_instance` now takes an exclusive `flock` on `gamelib-single-instance.lock`,
beside the socket in the `0700` directory. The first connect still runs without the lock, so a second
launch against a running GameLib never waits for it. A cold start then takes the lock, connects again,
removes the stale socket and binds, and releases the lock when `bind` returns. The loser of a race finds
the winner's listener on the second connect and becomes Secondary. The wait is polled with `LOCK_NB` and
bounded at 2 s. Release is an explicit `LOCK_UN`, so a child that inherited the descriptor cannot keep
the lock held. If the lock cannot be had (timeout, unopenable file, a filesystem without `flock`), one
WARN is logged and the old sequence runs, so a real bind failure is still `PrimaryWithoutListener`
(T-34.5-G6-24). The lock file is never deleted. The code moved to the new file
`src-tauri/src/single_instance/unix_socket.rs`, which is also what lets it be linted for Linux and macOS
from a Windows machine.

**Windows.** There was no two-Primary window: `CreateMutexW` decides the role atomically. The loser's deep
link was lost in the same moment, though. The winner creates its pipe in `main()` but only calls
`ConnectNamedPipe` once the accept loop starts, after the sidecar is spawned. By then the loser had
written its line and exited, and Windows reported error 232 (`ERROR_NO_DATA`). The loop treated that as a
failure, replaced the instance and dropped the line. The written bytes are still readable, so
`wait_for_pipe_client` now accepts 232 like `ERROR_PIPE_CONNECTED`. Unix has no equivalent, because the
listener backlog keeps the connection and its bytes until `accept`.

**Evidence run on this machine (Windows).**
- Cross-target clippy with `-D warnings` over the real `unix_socket.rs`, tests included, for
  `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin`, at MSRV 1.77.2. It type-checks and lints the
  file. It does not run it.
- The native Windows tests, with a RED run first: the hand-off test failed with OS error 232 before the
  fix and passes after. The mutex test shows one winner from two simultaneous starts.
- `cargo test --bin gamelib-shell` (1083 passed), the clippy ratchet with no ceiling change, and the jest
  source gate with its RED self-test.

**Evidence owed.**
- The unix tests have NOT run anywhere yet. They run on the ubuntu and macOS legs of `rust-test.yml` at
  the next push.
- The 88.3 UAT two-link command above has not been repeated live on a Mac or Linux machine.

**Left alone.**
- A `PrimaryWithoutListener` still removes the socket file at exit although it never bound it
  (`handle_exit`). That is older than this todo and separate.
- A third simultaneous cold start on Windows retries the busy pipe for 1 s and can still lose its link.
