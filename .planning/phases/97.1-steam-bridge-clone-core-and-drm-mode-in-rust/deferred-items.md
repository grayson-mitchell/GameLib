# Deferred items, phase 97.1

Out-of-scope discoveries logged by executors; not fixed in the plan that found them.

## Found during 97.1-05

- **`golden_launch_flow` is timing-sensitive under machine load.** `cargo test -p gamelib-steambridge --test golden_launch_flow`
  failed 2 of 5 runs on the 97.1-05 branch while the machine's load average was above 30 (other sessions compiling):
  `launch_flow--deadline-fires-before-first-match` answered "engine_ledger_mark_stopped: recorded, but the Rust never made it",
  no `showDialog` or toast, and the `steambridge-deadline` and `steambridge-session-ledger` registrants still held. It passed
  on the other runs with identical code, and nothing in 97.1-05 touches the launch, session or deadline modules (the plan's
  files are `clone/`, its tests and goldens, and the TS oracle). Looks like the deadline test racing a real-time budget; a
  paused-clock or generous-bound change would be its own fix. Not a regression of this plan.
