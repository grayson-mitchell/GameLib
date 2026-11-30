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
