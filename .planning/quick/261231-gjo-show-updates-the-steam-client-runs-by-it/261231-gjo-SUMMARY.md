---
phase: quick-261231-gjo
plan: 01
subsystem: steam-downloads
tags: [steam, downloads, steampoll, content-log]
status: complete

requires: []
provides:
  - 'Downloads lists every update the Steam client is running, under Managed by Steam'
  - 'gamelib-steampoll client_updates: a read-only watch, pushed on steamClientUpdates'
  - 'StateSink::is_native_installed, answered by the library owner'
affects: [downloads, steam-library]

key-files:
  created:
    - src-tauri/crates/gamelib-steampoll/src/client_updates.rs
    - src-tauri/crates/gamelib-steampoll/tests/client_updates.rs
    - src-tauri/crates/gamelib-steamlib/tests/native_installed.rs
    - src/frontend/state/SteamClientUpdates.ts
    - src/frontend/state/__tests__/SteamClientUpdates.test.ts
    - src/frontend/screens/DownloadManager/__tests__/steamManagedSection.test.tsx
  modified:
    - src-tauri/crates/gamelib-steampoll/src/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/src/sink.rs
    - src-tauri/src/steampoll_dispatch.rs
    - src/frontend/screens/DownloadManager/index.tsx
    - src/frontend/screens/DownloadManager/components/SteamManagedItem/steamManagedModel.ts

key-decisions:
  - 'D-01: a row needs both the log (it runs now) and the manifest of the installed game'
  - 'D-02: the watch only reads; a watched row has no Pause and no Cancel'
  - 'No game status is sent for a watched update, so Play, card labels and the sleep hold are unchanged'

requirements-completed: [QUICK-261231-gjo]

estimate:
  tokens: 170000
  tasks: 3
actuals:
  tokens: 33143
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 82ff051d45f1f0665825181a82e04edc190a1d10
plan_head_after: 32124e4e7d384b5f6005bab2fdfe5f6eaf7ee954

completed: 2026-12-31
---

# Quick 261231-gjo: Show the updates the Steam client runs by itself

**Downloads now lists an update Steam runs by itself, with its progress, from a read-only watch of
Steam's log and the installed manifests; an update GameLib handed to Steam is listed too.**

## Commits

| Task | Commit       | What                                                                 |
| ---- | ------------ | -------------------------------------------------------------------- |
| 1    | `b99b2c884a` | An update handed to Steam is listed under Managed by Steam           |
| 2    | `c395e46bca` | The read-only watch (`client_updates.rs`), owner seam, boot and exit |
| 3    | `32124e4e7d` | Push channel, store, rows and view                                   |

No locale file, golden, `STATE.md` or `ROADMAP.md` changed. No package added.

## Verification

Task 1: its jest run (17 passed) and prettier passed. The new page test failed before the change.

Task 2, all six commands passed:

- `cargo test -p gamelib-steampoll --test client_updates --test contracts`: 24 and 10 passed.
- `cargo test -p gamelib-steampoll -p gamelib-steampoll-cli -p gamelib-steamlib`: exit 0.
- `cargo test -p gamelib-shell --bin gamelib-shell -- steampoll`: 9 passed.
- `cargo clippy ... --all-targets -- -D warnings` and `cargo fmt --check`: clean.
- Windows-target clippy of `gamelib-steampoll`: clean.
- Meta jest (`rustSourceRules`, `tauriShellSource`, `steamPollChannelParity`): 414 passed.

Task 3 and the whole plan:

- Frontend jest of the named files: 512 passed.
- Meta jest of the named files: passed after the commit. Before it, `genI18nGateScope` A-17 failed,
  because it reads `git diff <base> HEAD` and the new store file was not committed yet.
- `codecheck`, `lint` (0 errors), `check:ipc-contract` (up to date), prettier: passed.
- `lint-translations`: 0 hard failures.
- `find-deadcode`: **fails**, not from this plan (below).
- `jest --selectProjects Frontend Meta Common Preload`: **13914 passed, 9 failed**, 29 skipped, none
  of the failures from this plan (below).

### Failures that are not this plan's

- `find-deadcode`: unused export `CLOSED_STEAM_DELETE_ROUTE` in
  `GamePage/actions/steamUninstallConfirm.ts`. This plan does not touch the file (last changed by
  `ef69d11064`, already in the base).
- `meta/__tests__/cargoFeatures.test.ts`: `zcheapstr` appeared in `Cargo.lock`, against the pinned
  crate-name set. `Cargo.lock` and the test are unchanged from the base; `8247fd42e3` (zbus/zvariant
  update) is the likely source. The test asks for a supply-chain review before the pin moves.
- `meta/__tests__/downloadHelperBinaries.test.ts`: the worktree lacks the gitignored
  `public/bin/.release_tags`.
- `meta/__tests__/shimAbiGate.test.ts`: 7 tests failed in the full run and passed when run again
  with the other two files (its cause under load was not investigated).

## Deviations from Plan

- Commit trailers name `Claude Sonnet 5.6`, the model that did the work and the one the harness
  attribution names; the dispatch prompt asked for `Claude Opus 5.6`.
- One commit per task, so there are no separate `test(...)` commits for the RED steps. RED was seen
  for Task 1, the owner test of Task 2 and Task 3. `tests/client_updates.rs` was written before the
  module but was not run without it.
- Added beyond the listed cases: a test that another Steam root drops the rows, one that an unknown
  total leaves `bytes` out, and a cap on a carried log line (`MAX_TAIL_BYTES`).
- A missing log (`NotFound`) resets what was read from it, so its rows end after the short wait.

## Limits

- The percent counts from the moment the watch attached. When GameLib starts in the middle of an
  update, what was downloaded before that is known only as far as Steam's log line or manifest says.
- On Linux, and while Steam runs two updates at once, the percent comes from the manifest and the
  log, which Steam writes seldom.
- An update that starts and ends between two checks never has a row. The game's version is then read
  at the next window focus, as before.
- Without a readable `content_log.txt` nothing is shown, because the manifest cannot tell a running
  update from a paused one.

## Owed live checks (not blocking)

They need a real Steam client; none has been run. macOS first; Windows and Linux are unproven. The
orchestrator records these in a pending todo (`ready: live-gate`).

1. An update Steam starts by itself shows on the Downloads page within about 10 s, and its percent
   moves.
2. Pausing it in Steam removes the row within about 20 s; resuming brings it back.
3. Quitting Steam in the middle removes the row within about 10 s.
4. While the row is there, Play on that game works as before.
5. When it finishes, the row and the update badge go, the game page shows the new version, and there
   is no toast or notification.
6. An update started from GameLib and handed to Steam shows with a Cancel. After Cancel, the game
   comes back with the note and no button.
7. GameLib started in the middle of a Steam update shows the row. The percent may be too low.
8. Quitting GameLib with a row up leaves no `nettop`, and `gamelib.log` names nothing still running
   at the exit deadline.

## Owed elsewhere

`graphify update .` is owed in the main checkout (not run in the worktree).

## Self-Check: PASSED

The three commits are ancestors of HEAD, the created files are in them, and no file was deleted.

## Live results (macOS, 2026-12-31)

The operator reported that every check passes, except that the percent was far from Steam's (14 % against about 80 %). Steam's
log for that update: `download 0/17938656, reuse 48359168/48359168, stage 48359168/68781008`. The percent now starts at the
share already on disk and the download fills the rest (`2d036f28ab`), for watched updates and for those GameLib handed to Steam. It
has not been looked at live again.
