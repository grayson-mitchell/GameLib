---
created: 2026-11-28T00:00:00.000Z
title: 'A rejected before-launch script strands the display-sleep blocker and leaves the launch without a done'
area: launch
severity: medium
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--before-script-rejects-releases-engine).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

When the before script cannot be started the catch around the launch releases the engine and rethrows. The display-sleep blocker stays held (the next launch of the same launcher then skips starting its own), no `done` is sent and the per-game log is never closed. The Rust funnel keeps this: it answers `Err("launch:script:before-failed")` after releasing only the engine.

## Fix

Route the failure through the same end every other failed launch takes (release the blocker, send `done`, close the log).

## Resolution (quick 261128-dt8, 2026-11-28)

**Cause.** The before-script arm of `lead` in `funnel/run.rs` released only the engine and answered
`launch:script:before-failed`, as the TS catch had. The display-sleep blocker stayed held, and because `ctx.power` kept
its id the next launch on the same context skipped `Preventing display from sleep`. The card stayed on `launching` and
the game's log never got `End of log`.

**Change.** The arm keeps the engine release first, where the TS had it, then calls `end_before_launch`. That helper
came from quick 261128-dt7 and is shared with the engine-step failure: it releases the blocker, sends `done` and closes
the log. The Err text is unchanged.

**Golden.** `funnel--before-script-rejects-releases-engine` covers this exit. `golden/funnel/deltas.json` now records
`before-script-failure-ends-the-launch`, and the replay appends the engine-throws release tail to that one case; no
recorded file is edited. `a_rejected_before_script_ends_like_a_failed_engine_step` pins the order and the exact text.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS side
changes. `playtime.rs` needed no change: by the before script it has only written `firstPlayed`, a finished write and no
held resource.

**Verified.** `--test funnel` 8 to 9 passed, `--lib funnel::` 22 and `single_flight` 13 unchanged, clippy `-D warnings`
and `cargo fmt --check` clean. Code commit `50e14ff9e`.
