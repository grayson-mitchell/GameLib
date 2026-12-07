---
created: 2026-11-28T00:00:00.000Z
title: 'A launch with cloud saves sends done, then syncing-saves, then done again'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: funnel--saves-download-rejects-logs-and-goes-on).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

After the game ends with `autoSyncSaves` on and the network up, the funnel sends `done`, then `syncing-saves` for the upload, then `done` again. The renderer sees the game finished and then busy again. Copied as recorded (`funnel/run.rs`, the upload block).

## Fix

Send `syncing-saves` for the upload without the first `done`.

## Resolution (quick 261128-dtb, 2026-11-28)

**Cause.** The upload block of the tail of `lead` in `funnel/run.rs` sent `done`, then `syncing-saves`, as the TS did
(`launcher.ts` 425 and 431 before 88.3-17). The final `done` followed the upload.

**Change.** The upload block now opens with `syncing-saves`, and the launch's one `done` follows the upload. The
renderer's `handleGameStatus` now lets `syncing-saves` replace a game's entry. The first `done` was what let the renderer
show the upload: it removed the entry, so the `syncing-saves` came in as a new one. Without that `done`, a `syncing-saves`
after `playing` was dropped, and the card would have stayed on Playing, Stop button included, until the end.

**Golden.** `golden/funnel/deltas.json` now records `save-upload-sends-no-first-done`. The funnel replay drops that one
`done` from the seven recorded upload cases (`funnel--pairwise-02`, `-05`, `-07`, `-10`, `-13`, `-16` and
`funnel--saves-download-rejects-logs-and-goes-on`). The single_flight replay drops it from its one cloud-saves launcher
case, and its module doc names the delta. No recorded file is edited.
`a_cloud_saves_upload_sends_syncing_saves_without_a_done_first` pins the five statuses on
`funnel--saves-download-rejects-logs-and-goes-on`. The renderer's hot-path test pins playing, syncing-saves, done.

**TS side and `files:`.** `src/backend/launcher.ts` was deleted in 88.3-17 (`6a42fbb6e`), so nothing on the backend TS
side changes. `playtime.rs` needed no change: it emits only `runsForMeChanged`, never a game status.

**Verified.** `--test funnel` 12 to 13 passed, `--test single_flight` 13 and `--lib funnel::` 22 unchanged, clippy
`-D warnings` and `cargo fmt --check` clean. `libraryState.test.ts` 51 to 52, the sleep-assertion and play-latch suites 36,
prettier, ESLint and codecheck clean. Code commits `9e2ed9c6c` (funnel) and `9cf646349` (renderer).
