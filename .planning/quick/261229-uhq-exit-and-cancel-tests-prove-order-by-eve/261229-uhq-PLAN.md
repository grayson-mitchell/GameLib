---
phase: quick-261229-uhq
plan: 01
type: execute
autonomous: true
source_todo: .planning/todos/completed/2026-12-24-exit-run-and-two-sessions-tests-depend-on-machine-speed.md
---

# Exit and cancel tests prove order by events

1. `exit_run.rs`: helpers that wait for each other's start marker; the same overrun under a short and a long bound; the
   registrant test waits for the helper's start marker and releases it, instead of two sleeps.
2. `fetch.rs`: cancel once the failed attempt is recorded, inside a backoff of an hour.
3. `valve_net.rs`: assert the registrant through `Shutdown::held` before the cancel.

Verify: the three test targets, plain and under CPU load; each test fails when the code it covers is broken; clippy;
`cargo fmt --check`. Prettier: only ignored paths (`.planning`) and Rust files are written, so `prettier --check` would
prove nothing and is omitted.
