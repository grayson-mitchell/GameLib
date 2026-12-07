---
created: 2026-11-28T00:00:00.000Z
title: 'The runs-for-me record reads its store twice per write, and a push failure after a good write is reported as a failed record'
area: launch
severity: minor
platform: any
ready: code
found_by: 'Phase 88.3 (recorded as a D-20 candidate by 88.3-01 or 88.3-02, ported as recorded by plan 88.3-05; cases: record-darwin-unset-at-threshold, record-darwin-push-throws-after-the-write-is-logged-and-swallowed (golden runs_for_me)).'
files:
  - src/backend/launcher.ts
  - src-tauri/crates/gamelib-launch/src/funnel/run.rs
  - src-tauri/crates/gamelib-launch/src/funnel/playtime.rs
---

## Problem

`recordPlaySession` reads the whole `games` map once to decide and again inside `writeAndPush`; a push to the renderer that fails after the write persisted is logged as `could not record play session`, though the record was kept. Copied as recorded in `funnel/playtime.rs` (`record_play_session_with`, `write_and_push`).

## Fix

Read once and pass the map down; log a failed push as a push failure.

## Resolution (quick 261128-r54, 2026-11-28)

**Cause.** `recordPlaySession` read the `games` map to decide, and `writeAndPush` read it again to build the next
record. The write and the push shared one `try`, so a renderer push that failed after the store write persisted was
logged as `could not record play session`. The Rust port (`record_play_session_with`, `write_and_push`) copied both as
recorded. The todo's `files:` named `src/backend/launcher.ts` and `funnel/run.rs`; at HEAD the TS lives in
`src/backend/runsForMe/index.ts` and `run.rs` only calls `record_play_session`, whose signature is unchanged, so
neither was edited.

**Change.** `writeAndPush` is now `writeRecord` (TS) and `write_record` (Rust): it takes the already-read map, sets the
key and writes, and reads and pushes nothing. A record reads the store once and passes the map down. The user toggle
(`setRunsForMeByUser` / `set_runs_for_me_by_user`) also reads once and pushes after the write; its push failure still
reaches the caller, as before. A push that fails after a kept write is its own warning, `Runs for me: recorded the play
session for <app>, but could not push it to the renderer: <reason>` (TS: `String(error)`; Rust: the fixed word `push`,
T-88.3-09), followed by the usual auto-set info line, because the record was kept. A failed read or write still logs
`could not record play session`. The success order (write, push, info) is unchanged.

**Golden.** `golden/runs_for_me/vectors.json` keeps its 58 vectors: the 12 record vectors that reached the write now
show one read, and the push-throws vector shows `[warning, info]` with its write kept. `runsForMe.vectors.test.ts` is
`describeSkipOnWindows`, so its write mode cannot run on this Windows host; the file was updated by a scripted
transform, and the committed file was then checked against the real TS by running a temporary unskipped copy of the
vectors suite (67 passed, copy deleted). Ubuntu CI's compare run is the standing check. No funnel golden moved: reads
are not recorded there.

**Verified.** jest `runsForMe` 7 passed / 65 skipped to 9 passed / 66 skipped (the two new tests were red at HEAD: 2
reads; the warning said `could not record play session`); `--test golden_runs_for_me` 2 to 3; `--lib funnel::playtime`
3 and `--test funnel` 18 and `--test single_flight` 18 unchanged; clippy `-D warnings`, `cargo fmt --check`, scoped
prettier and `pnpm codecheck` clean. Commit `8afd4462a`.
