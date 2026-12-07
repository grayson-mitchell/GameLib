---
created: 2026-11-28T00:00:00.000Z
title: 'A failing Wine check, or a failing persist of the bottle wine, escapes the launch with the blocker, the log and the status all left open'
area: launch
severity: medium
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: src/backend/launcher.ts runLaunchEventCallback (no golden case: the recorder's check never rejects after a scripted answer)).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`checkWineBeforeLaunch` and `persistBottleWineVersion` are awaited with no catch, unlike the engine step (which releases the blocker, sends `done` and closes the log). A rejection leaves the display-sleep blocker held, the per-game log open and no `done` sent, and the engine selection is not released for the persist (only reachable when no engine controls the launch). The Rust funnel copies it: `Err("launch:wine-check:<word>")` and `Err("launch:persist-bottle-wine:<word>")` with nothing released. No golden case covers it.

## Fix

Wrap both in the same end the engine step's catch uses (release the blocker, send `done`, close the log).

## Resolution (quick 261128-dt7, 2026-11-28)

**Cause.** The Wine-check block of `lead` in `funnel/run.rs` had four exits that answered Err with none of the engine
step catch's three calls: `launch:wine-check:runner`, `launch:wine-check:<word>`, `launch:wine-settings-write:<word>`
and `launch:persist-bottle-wine:<word>`. The display-sleep blocker stayed held, the frontend status stayed `launching`
and the per-game log was never closed.

**Change.** `end_before_launch` holds the engine catch's three calls in its order: release the blocker, send `done`,
close the log. The engine-step failure, the refused engine and the not-ok Wine check use it, and so does the Wine-check
block's one Err arm, which covers the wine-settings write (part of the TS `checkWineBeforeLaunch`) together with the
check and the persist. The Err texts are unchanged. No engine release was added: the block runs only when no engine
controls the launch, so there is no selection to release.

**Tests.** One golden case (`...the-wine-check-runs-as-today-no-overlay-no-release`) scripts no answer for the check,
so the TS recorder's check rejected and the golden ends there with nothing released. It now gains the four release
events through a new documented delta in `golden/funnel/deltas.json`,
`wine-check-failure-ends-like-an-engine-step-failure`; no recorded `expected/` file is edited. Three non-golden tests in
`tests/funnel.rs` compare a rejected check, a failed wine-settings write and a failed bottle-wine persist against the
golden's prefix and the engine-throws release tail. `RecordingHooks::with_persist_bottle_wine_version_reply` scripts
the persist's failure.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the TS side
changes. `playtime.rs` needed no change: by the Wine check it has only written `firstPlayed`, a finished write.

**Verified.** On the Windows host (commit `e0c9559f8`): `--test funnel` 8 passed (5 before), lib `funnel::` 22,
`single_flight` 13, clippy `-D warnings` and `cargo fmt --check` clean.
