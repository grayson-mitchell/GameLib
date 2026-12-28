---
phase: quick-261227-hqe
plan: 01
subsystem: downloads
status: complete
tags: [downloads, queue, gog, gogdl, redistributables, notifications]
key-files:
  modified:
    - src-tauri/crates/gamelib-downloads/src/actor.rs
    - src-tauri/crates/gamelib-downloads/src/element.rs
    - src-tauri/crates/gamelib-downloads/src/handle.rs
    - src-tauri/crates/gamelib-downloads/src/notify.rs
    - src-tauri/crates/gamelib-downloads/src/run.rs
    - src-tauri/crates/gamelib-downloads/tests/regressions.rs
    - src-tauri/crates/gamelib-downloads/tests/golden_queue.rs
    - src-tauri/crates/gamelib-downloads/tests/common/fakes.rs
    - src-tauri/crates/gamelib-gog/src/runner.rs
    - src-tauri/crates/gamelib-gog/src/redist.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/src/downloads_dispatch.rs
    - src-tauri/src/downloads_host.rs
    - src/common/types.ts
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/status.ts
    - src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/status.test.ts
    - public/locales/en/gamelib.json
    - meta/i18nCatalogPresenceBaseline.json
decisions:
  - A pause is per download; only the offline hold covers the whole queue
  - A gogdl run is failed by the two whole stderr lines it prints when it gives up, whatever its exit code
  - A redistributables lookup with no install info is a failure, not "none needed"
  - A game nobody has a title for is shown as "A game"; the app id appears only in logs
actuals:
  tokens: 35536
  tasks: 3
  commits: 4
commits: 4
plan_head_before: 2105f7f5ce5174418d01e6c54bcbae5b0fa3f885
plan_head_after: 38287b0c6a909396ac573e0385f37c580736c833
completed: 2026-12-27
---

# Quick 261227-hqe: Downloads, three bug fixes

A pause or a removal now starts the next waiting download, a gogdl run that gives up is recorded as
failed, and download notifications name Steam games and never show an app id.

## Commits

| Commit       | What                                                                                  |
| ------------ | ------------------------------------------------------------------------------------- |
| `27b58282f8` | Queue actor: per-download pause and deferral; pause, cancel and removal move the queue |
| `125cfc2d95` | A paused download has its own Resume button (IPC and UI)                               |
| `a31f419a0b` | A failed gogdl download is not recorded as installed; redistributables rule            |
| `38287b0c6a` | Notifications name a Steam game and never show an app id                               |

## Open todo

`2026-12-25-resumed-gog-download-listed-finished-with-nothing-installed.md` stays in
`.planning/todos/pending/`. The code defect is fixed, but nobody has confirmed that it caused the
11:35:53 run. Close it once the operator's Windows `install.log` of that run, or of a new one like
it, has been read.

## Deviations from the plan

1. `tests/golden_queue.rs` is changed although it is not in `files_modified`.
   `pause_mid_run_keeps_head` asserted the old pause rule. It is a test, not a recorded fixture.
2. [Rule 1] A redistributables lookup whose install info is `null` (offline, signed out, failed
   run) answered `Ok(None)`, which the actor reads as "none needed" and would have marked the game
   `needsNoRedist`. It is now an error. A manifest without a `dependencies` key still answers none.
3. `RedistDepot` gained `installer_path`. The parsed `executable` needs both path and arguments,
   the boot check reads the path alone, and the recorded manifest has a path without arguments.
4. A run is marked stopped by app and runner, not by app name alone, so stopping one store's entry
   cannot stop another store's run of the same name.
5. `Command::Remove` takes the cancel path when the entry has any run in flight (a paused one still
   unwinding included) or a queued start.
6. The finished history strips `needsNoRedist` as well as `userPaused`.
7. A malformed `resumeCurrentDownload` payload is now refused as `invalid_type` (was `too_big`).
8. Two of the regression tests the plan said to change were also renamed, because their names
   stated the old rule.
9. `src-tauri/src/ipc_contract.rs` was regenerated and did not change.

## Behaviour worth knowing

- A game queued before the redistributables entry existed carries no `needsNoRedist`. If that entry
  is later moved ahead of it and paused, the game is held until the redistributables are resumed or
  removed. This follows the plan's rule.
- The Resume button itself has no render test. `classifyWaitingRow`, which decides when it is
  offered, is tested.

## Verification

All run in the worktree with its own `src-tauri/target`.

| Command                                                                                 | Result                                |
| --------------------------------------------------------------------------------------- | ------------------------------------- |
| `cargo test --locked -p gamelib-downloads`                                              | pass (82 regressions among them)      |
| `cargo test --locked -p gamelib-gog`                                                    | pass, 0 failed                        |
| `cargo test ... -p gamelib-shell --bin gamelib-shell -- downloads_ native_router ipc_contract` | 232 passed, 0 failed            |
| `cargo test ... -p gamelib-shell --bin gamelib-shell` (all)                             | 2197 passed, 0 failed, 2 ignored      |
| `npx jest` (all)                                                                        | 664 suites passed, 2 skipped; 13354 tests passed, 29 skipped |
| `cargo clippy -p gamelib-shell -p gamelib-gog -p gamelib-downloads --all-targets`       | no warnings or errors                 |
| `cargo fmt -- --check` on the three crates                                              | pass                                  |
| `pnpm check:ipc-contract`, `pnpm codecheck`                                             | pass                                  |
| `pnpm lint`                                                                             | 0 errors, 231 warnings; ratchet PASS  |
| `pnpm find-deadcode`                                                                    | PASS                                  |
| `pnpm lint-translations:gamelib`                                                        | 0 hard failures (26832 findings)      |
| `pnpm i18n-churn-guard`                                                                 | clean                                 |
| `git diff --quiet ac268dd1d9 --` on the downloads and gog fixtures                      | unchanged                             |
| `npx prettier --check` on the written TS and JSON files                                 | pass                                  |

`public/locales/en/gamelib.json` is prettier-ignored, so no formatter check covers it.

Seen failing before the fix: 27 queue regression tests (before the actor change), the gogdl
give-up golden test (status `done` instead of `error`), and the three title tests (with
`notify.rs`, `run.rs` and `actor.rs` restored to their previous commit).

Setup only, nothing committed: `pnpm install`, `pnpm exec vite build`, and the gitignored helper
binaries copied from the main checkout's `public/bin` so that the shell crate compiles.

Not run: the app, any real store download, every live check below, Windows and Linux builds, and
`graphify update` (the worktree has no `graphify-out`). `STATE.md`, `ROADMAP.md` and the todos are
untouched.

## Owed live checks

None has been run.

**Windows**

1. Two GOG or Epic downloads: pause the running one. The other starts and the paused one sits under
   Up Next with "(Paused)" and a Resume button. Press Resume: it waits, then runs when the other
   ends.
2. The same, then remove the paused one with Stop & Keep Files, and once with Delete Files. The
   partial folder is kept or gone accordingly, and nothing else is touched.
3. Pause a GOG download part way, resume it, and let it finish. If it ends within seconds with
   nothing installed, it must not be shown as done: the toast says "Installation Failed" and the row
   in the list says "(Canceled)", which is today's label for a failed GOG, Epic or Amazon download
   (a separate todo changes it to "(Failed)" with Retry). Please send that run's per-game
   `install.log`; the one of 11:35:53 for game 1207658777 is also still wanted.
4. Install two Windows GOG games that need the same redistributables. "Galaxy Common
   Redistributables" runs before the first only.
5. Queue a Windows GOG game that needs the redistributables, with an Epic download behind it, and
   pause "Galaxy Common Redistributables" while it runs. The Epic download starts and the GOG game
   does not. Resume the redistributables: they run after the Epic download, then the GOG game.

**macOS**

1. Windows check 1, with one Steam bridge game and one GOG or Epic game.
2. With one download paused by hand and another running, turn Wi-Fi off and on. The running one
   stops and continues; the paused one stays paused.
3. Pause the only download, turn Wi-Fi off, then queue a second one. The second waits and starts
   when Wi-Fi is back; the first stays paused.
4. Quit with one paused and one waiting, then start again. The waiting one continues and the paused
   one stays paused. (A waiting Steam download is offered for resuming and does not start by itself,
   as before.)
5. Quit with a Steam download waiting, start again, and queue another download. The new one starts;
   the Steam one stays under Up Next with a Resume button.
6. Pause a Steam download that the Steam client itself runs (not a bridge game), with another
   download waiting. Note whether both now run at the same time: GameLib starts the next one, but
   Steam may keep downloading its own.
7. Let Steam games auto-update. The first line of "Update Started" is the game's name.

**Linux** (on the Linux box)

1. Windows checks 1 and 3 with a native Linux GOG game.

## Self-Check: PASSED

The four commits are ancestors of HEAD and the 22 files listed above are the files of
`git diff --name-only 2105f7f5ce HEAD`.

## Gap closure after the first verification

Merged as `d547a6d8d4` (commits `be46f33c9d`, `c82e36e5a8`, `093664ad4f`).

- A cancelled run that ends after the same title was queued again no longer removes the new entry.
- An entry that a cancel could not remove (the queue could not be saved) does not start again by itself.
- Removing `gog-redist` from below the head starts the games it was holding back. Removing any other entry below the head does not move the queue on: only the redistributables hold other entries back.
- `cancel` reads the entry's index after its DLC entries have left the queue.
- Tests now cover the `"steam"` title arm and the Up Next row's Resume and remove buttons.

Remaining gap, from reading only: if the retry at the end of a cancelled run cannot save the queue either, the entry stays and a later queue event could start it.
