---
created: 2026-12-05T12:00:00.000Z
title: "gamelib-depot delta.rs wait_for (10 s) timed out under the full-workspace cargo test load"
area: steam
files:
  - src-tauri/crates/gamelib-depot/tests/delta.rs (wait_for: 400 x 25 ms)
severity: minor
platform: any
ready: code
---

## Problem

The 90.2-27 close-out gate ran `cargo test --workspace` at `db2565916` with the crate and shell suites before it, and
`delta_cancel_before_commit_keeps_old` failed with `timed out waiting for the hanging chunk to be requested`
(delta.rs:307). Under that run the `delta` test binary took 338.65 s. Run alone, the same test passed in 0.15 s
(`cargo test -p gamelib-depot --test delta delta_cancel_before_commit_keeps_old`).

90.2 made no commits under `src-tauri/crates/gamelib-depot`. The helper `wait_for` polls 400 times at 25 ms, a 10 s
ceiling. A loaded machine can starve the download worker past that before it requests the hanging chunk. This is a
test-timing flake, not a product defect.

## Fix

Raise the `wait_for` ceiling (for example to 60 s; it returns as soon as the condition holds, so a green run does not
slow down), or make the hanging-chunk server signal a channel the test blocks on with a generous timeout. Then re-run
the full `cargo test --workspace` gate to confirm the flake is gone.

## Resolution (2026-12-23)

Raised the ceiling from 10 s to 60 s in all four copies of `wait_for` in the crate's tests (`delta.rs`, `job_install.rs`,
`job_modes.rs`, `support/delta_env.rs`) in `8c18dcd4d7`. `cargo test --workspace --no-fail-fast` then passed (exit 0). The
`delta` binary took 0.24 s in that run, against 338.65 s in the failing one, so the original starvation did not recur and
the new ceiling has not been exercised under it.
