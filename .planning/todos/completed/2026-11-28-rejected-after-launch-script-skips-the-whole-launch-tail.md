---
created: 2026-11-28T00:00:00.000Z
title: 'A rejected after-launch script skips the whole tail of the launch'
area: launch
severity: medium
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--after-script-rejects).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

The after script runs in the launch promise's `finally`; when it cannot be started the log is not closed, presence is not cleared, the blocker stays held, no play time is recorded and no `done` is sent. Only the engine is released. The Rust funnel keeps this: `Err("launch:script:after-failed")` after the engine release.

## Fix

Catch the script's failure, log it, and run the rest of the tail.

## Resolution (quick 261128-dt9, 2026-11-28)

**Cause.** The `finally` block of `lead` in `funnel/run.rs` closed the log only when the after script started, released
the engine, then returned the after-script failure text, as the TS `.finally` had. That skipped the log close, the
presence clear, the blocker release, the play time and runs-for-me record, the recent-game write and `done`.

**Change.** A failed after script now writes a fixed Backend warning, `The after script of <title> (<app>) could not be
started; finishing the launch without it`. The log closes and the engine is released on every path, and the rest of the
tail runs unchanged. The Play answers as the game ended and is no longer a rejection; the old text had no other caller.
`session.finish()` is unchanged: the script was tried, so nothing is owed.

**Golden.** `funnel--after-script-rejects` covers this exit. `golden/funnel/deltas.json` now records
`after-script-failure-runs-the-tail`, and the replay gives that one case the warning, `End of log` and the tail of
`funnel--engine-skip-wine-check-runs`, whose scenario matches in every fact the tail reads. No recorded file is edited.
`a_rejected_after_script_is_logged_and_the_tail_runs` pins the order, the warning, the play and the match.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS side
changes. `playtime.rs` needed no change: the tail already calls it, and it is now reached.

**Verified.** `--test funnel` 9 to 10 passed, `--lib funnel::` 22 and `single_flight` 13 unchanged, clippy `-D warnings`
and `cargo fmt --check` clean. Code commit `5116e8884`.
