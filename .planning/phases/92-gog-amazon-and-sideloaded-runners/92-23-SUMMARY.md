---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 23
subsystem: rust-port
tags: [rust, gog, uninstall, repair, import, move, safety, golden, shutdown-contract, d-13, d-17, d-19, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-21 game::{Status, InstallPorts, log_writer, send_game_status, disk_size}, game::update::uninstaller_product_ids and tests/install_golden/mod.rs; 92-22 saves::sync_saves::forget_timestamps; 92-20 boot::init::redist_check; 92-19 library::install_info; 92-18 library::overlay::{refresh_installed, game_info}, library::manifest::create_missing_gogdl_manifest; 92-16 elevation::{gog_uninstall_step, run_elevated_steps}, setup::{announce_uninstall_elevation, wait_for_permission_notice, setup}; 92-15 auth::credentials; 92-14 runner::run_gogdl; 92-11 golden/install; gamelib-launch move_install::{LaunchMover, move_on_unix, move_on_windows}; gamelib-safety"
provides:
  - "game::keep_saves::{KeptSavesPlan, plan_kept_saves, install_save_locations}: keepSaves.ts, folded with gamelib_safety::safe_path::{fold_key, is_strictly_inside}"
  - "game::uninstall::{uninstall, force_uninstall, RemovalInputs, removal_request, ALREADY_RUNNING, FAILED}: GOGGame.uninstall and forceUninstall; every tree delete through MoveSpawner::{check_removal, remove_tree}"
  - "game::repair::repair, game::import::import_game, game::move_install::{move_install, record_install_path, RecordFailure}"
  - "CLI-only ops gog_uninstall ([appName, {shouldRemovePrefix}, removal, RunnerHost]), gog_force_uninstall ([appName]), gog_repair ([appName, RunnerHost]), gog_import ([appName, folderPath, RunnerHost]) and gog_move_install ([appName, newInstallPath, removal, RunnerHost])"
  - "tests/lifecycle_stub.rs (15), tests/shutdown_repair_stub.rs (1), the lifecycle replay in tests/golden_install.rs (32 of 32) and the mover of tests/install_golden/mod.rs"
  - "golden/install/deltas.json: 7 new keys (18 in the file with 92-16's two and 92-21's nine)"
affects: [92-24, 92-25, 92-26, 92.1, 92.2]

actuals:
  tokens: 46037   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (184148 chars)
  tasks: 3
  # MEASURED: git rev-list --count a96176fce3..HEAD is 6 and all six are 92-23 commits (the docs commit follows).
  commits: 6
plan_head_before: a96176fce3e0ac2f7c6693f2e5ba8e140f3177e1
plan_head_after: bb21dd1ac25a68048521a70f73298d98cc91ea86

tech-stack:
  added: []
  patterns:
    - "The safety seam is a parameter: every op that deletes takes the install mover's MoveSpawner (LaunchMover in production, a LifecycleMover in the replay), so a test scripts a refusal and the same seam really deletes through gamelib-safety"
    - "A guarded delete is check_removal then remove_tree; the first item that is not yes names the reason, and no blocking item is the fixed bad-reply"
    - "A census the caller could not read is None and refuses (known-installs-unreadable); the caller's census is joined with the GOG installs the crate holds, without the title's own key"
    - "The replay's mover creates the destination of a move that worked (a fake move moves nothing, and the library notes an install folder that is missing)"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/game/keep_saves.rs
    - src-tauri/crates/gamelib-gog/src/game/uninstall.rs
    - src-tauri/crates/gamelib-gog/src/game/repair.rs
    - src-tauri/crates/gamelib-gog/src/game/import.rs
    - src-tauri/crates/gamelib-gog/src/game/move_install.rs
    - src-tauri/crates/gamelib-gog/tests/lifecycle_stub.rs
    - src-tauri/crates/gamelib-gog/tests/shutdown_repair_stub.rs
    - .planning/todos/pending/2026-12-13-gog-import-answers-done-when-the-install-info-is-unavailable.md
    - .planning/todos/pending/2026-12-13-gog-running-elevated-log-line-names-the-folders.md
  modified:
    - src-tauri/crates/gamelib-gog/src/game/mod.rs
    - src-tauri/crates/gamelib-gog/src/game/update.rs
    - src-tauri/crates/gamelib-gog/tests/golden_install.rs
    - src-tauri/crates/gamelib-gog/tests/install_golden/mod.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, the safety seam): as planned, a MoveSpawner passed in. uninstall and move_install take it as a parameter beside InstallPorts (InstallPorts is unchanged: the plan's signature), and the route builds LaunchMover from the context's launch"
  - "Assumption-delta 2 (Decision 2, removal): RemovalInputs { knownInstalls, protectedRoots, knownTitles } with knownInstalls the ctx.rs KnownInstalls alias (null is a census that could not be read and refuses); joined with the GOG installs the crate holds (legendary joined_known) minus the title's own key, the caller's protected roots and the home floor (<home>, Desktop, Documents, Downloads, Applications)"
  - "Assumption-delta 3 (Decision 3, repair sends no progress; FLAGGED against the outline row): as planned, the TS passed no output handler (games.ts:1107-1114): repair is not observed, its answer is the run's ExecResult"
  - "Assumption-delta 4 (Decision 4, uninstallers; FLAGGED): uninstall runs only unins000.exe (parity); the .ini reader and the DLC uninstallers stay 92-21's update"
  - "Assumption-delta 5 (Decision 5, TS-owned state): removeShortcuts, removeNonSteamGame, addShortcuts and the import's redistributables push stay in the TS caller; gog_import answers the queue element as redistQueue (gog-lifecycle-post-steps-run-in-ts)"
  - "uninstall and move_install take no RunnerHost: neither runs gogdl, and the Wine and elevation ports carry the host; the ops still decode it (the shell appends it for every runner-host op)"
  - "The library lookups of import and record_install_path use overlay::game_info (the in-memory entry, else the persisted one), not the in-memory map alone, so an op over a context that has not run init still finds the game"
  - "The seven keys: four at parity commit (gog-lifecycle-post-steps-run-in-ts, gog-move-old-folder-delete-through-safety, gog-move-logs-name-no-path, gog-import-failures-carry-no-runtime-text) and three fix commits (gog-uninstall-logs-name-no-path, gog-lifecycle-refuses-an-app-in-flight, gog-move-undoes-when-the-record-fails). The robocopy and Windows-destination differences of the shared mover (91's golden/move keys) are folded into gog-move-old-folder-delete-through-safety rather than three more keys"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan completes the install family of SC1 (setup/redist 92-16, install/update 92-21, the rest here)

duration: about 14h elapsed, 2026-12-13 (cargo ran slowly beside the concurrent session)
completed: 2026-12-13
---

# Phase 92 Plan 23: GOG repair, move, import and uninstall Summary

**`gog_uninstall`, `gog_force_uninstall`, `gog_repair`, `gog_import` and `gog_move_install` in Rust: an uninstall removes the install folder and the support folder through `gamelib-safety` around the save folders it keeps (a refusal, an unknown verdict or a census that could not be read changes nothing), an import of another product's folder is refused before any write, a move removes its old folder through the same guard, and a repair, a move and an import in flight end on the abort id or the shutdown token; `golden/install` `repair--`, `import--`, `move--` and `uninstall--` replay at 32 of 32 with seven named deltas.**

## What was built

- **`game/keep_saves.rs`.** `keepSaves.ts`: `install_save_locations` resolves the cloud-save templates under `<?INSTALL?>` against the install folder (every other variable resolves outside it and is dropped), `plan_kept_saves` answers `WholeTree { root_save }`, `Around { root, kept, remove }` (the exact entries to delete, sorted by UTF-16 code unit, descending only into a real directory on a kept save's ancestor chain) or `Unreadable`. Every path is canonicalised and folded component by component with `fold_key` and compared with `is_strictly_inside`, never as text; the walk is synchronous and runs on the blocking pool.
- **`game/uninstall.rs`.** `uninstall` in the TS order: the record is looked up before any path is joined; the whole install folder and the support folder are checked together before anything runs; `unins000.exe` runs (elevated on a Windows host behind the permission notice and its lead, in the game's own prefix elsewhere unless the prefix goes too); the kept-saves plan; one guarded delete (check then remove) over both folders; only then the manifest (unlinked as a file only), the record, `refresh_installed`, `forget_timestamps` and `pushGameToLibrary`. A refusal or a failed delete is the answer (`{stdout, stderr: <reason>, refused | failed: true}`) with the `removalRefusedNotice` sent, never an error. `removal_request` builds the request (`install` or `install-N` targets with the canonical install folder as their trust root, `support` under the support root, `gog:<app>` as the self key). `force_uninstall(ctx, app)` drops only the entry, refreshes and pushes; it deletes no file (92-26 calls it).
- **`game/repair.rs`.** `gogdl repair` under the app's abort id, the message prefix `Repairing <app>` and the `repair` log writer, not observed (the TS passed no handler); no credentials answers the TS text with no run; the branch password is a `Secret` after `--password` only. The answer is the run's `ExecResult`.
- **`game/import.rs`.** `gogdl import <folder>` with the folder through `lexical_check`; an answer for another product is refused with the TS text before any write; a re-import keeps the previous record's other fields (`versionEtag`, `pinnedVersion`, `branch`, ...) and the import-owned ones win; then `refresh_installed`, `create_missing_gogdl_manifest`, `redist_check` and `pushGameToLibrary`. `gog_import` answers `redistQueue` (the element the TS pushed, built with the library's own `gog-redist` entry or its stand-in) for the 92.1 shim.
- **`game/move_install.rs`.** The shared mover (`move_on_unix`, `move_on_windows`) over this title with a `RemovalGuard` built from `RemovalInputs`; `record_install_path` (the Mac folder name appended only when the path lacks it); `setup` again without the redistributables for a Windows build on a host that can run it; `undo_move` (fix 3).
- **`game/mod.rs`.** The five ops, strict decoders (`deny_unknown_fields`, a plain app name, the fixed `<op>:bad-args`), and the three `pub(crate)` helpers of `update.rs` (the one edit there).
- **Tests.** `lifecycle_stub.rs` (15): the layout tracer over the real guard (`tracer uninstall removed=33 installed=0 pushed=1`), a nested install refused with `otherTitle`, a null census (`known-installs-unreadable`), a kept save folder, no seeded path in a log line, bad arguments, force-uninstall, the branch password only after `--password` (over the stub process), an abort id ending a held repair, the refused import, a re-import, a bad folder, and the record of a new path. `shutdown_repair_stub.rs` (1, alone in its binary): a held repair answers `gog_repair:shutdown` inside `ExitBudget::DEFAULT.drain_budget()`, every registrant is released and the stub's pid is gone.

## Replay

| What | Compared | Floor |
|---|---|---|
| `golden/install` lifecycle: `repair--` (5), `import--` (6), `move--` (8), `uninstall--` (13) | 32 | 32 (`LIFECYCLE_FLOOR`; the partition test sums 15 `setup--`/`redist--`, 25 `install--`/`update--` and these to the manifest's 72) |
| `golden/install` `install--` and `update--` (92-21, unchanged) | 25 | 25 |
| `gogFixtureRedaction` (jest, run once on its own) | 20 tests | `FILES_FLOOR` 725, unchanged: no fixture file was added |

A case compares the answer; every gogdl call (the decoded command, runner, environment, sanitizer, abort id, message prefix, observe, log writers); the renderer's frames; the `Gog` and `Backend` log lines; `installed.json` after; the files under the install folder and the gogdl config folder (a folder that cannot be listed is a leaf of `unreadable`); every safety request, by name, in order; the mover's probe and spawn calls; the Wine calls; the elevated launches, dialogs, notices and awaiting frames; and the ordered timeline. A tempdir copy of a case with one field edited fails naming the case and the field (five edits: an answer, a safety request, a log line, a mover call, a gogdl argument). The layout case removes exactly the layout's `before` minus `after` set (33 files: 32 of the install root and the manifest).

`cargo test -p gamelib-gog -p gamelib-gog-cli -- --nocapture` ends with exit 0: 37 test-binary results, every one ok, 412 tests passed, `golden/install lifecycle compared 32 floor 32` and `golden/install compared 25 floor 25` (the other families' floors unchanged: auth 49, elevation 349 of 80, library 32, init 14, reads 47, parsers 105, presence_playtime 65, runner 33, saves 61, setup/redist 18, http requests 237). It ran in about two hours: `syspolicyd` scanned each freshly built test binary beside the concurrent session's `cargo`.

## Deltas

| Key | Cases | What differs | Commit |
|---|---|---|---|
| `gog-lifecycle-post-steps-run-in-ts` | the nine uninstall cases that push the game and `import--darwin--scratch-copy` | `removeShortcuts`, `removeNonSteamGame`, `addShortcuts` and the redistributables queue calls are TS-owned (Decision 5); `redistQueue` carries the element | `d72f6c188d` |
| `gog-move-old-folder-delete-through-safety` | `move--darwin--gnu-rsync`, `--openrsync`, `move--win32--robocopy`, `--robocopy-exit-0` | `rm -rf` is a check and a removal of one request; robocopy copies (`/E`) and removes through the guard after an exit below 8 (read by its bits); the Windows destination is built with Windows separators | `d72f6c188d` |
| `gog-move-logs-name-no-path` | all eight `move--` cases | `Moving <title> to <path>`, the mover's lines and `Error moving ... <path> ...` | `d72f6c188d` |
| `gog-import-failures-carry-no-runtime-text` | `import--darwin--unparsable`, `--scratch-copy` | no V8 excerpt, no HTTP library text, no URL in a log line or an answer | `d72f6c188d` |
| `gog-uninstall-logs-name-no-path` | the eleven uninstall cases that get past the pre-check | `Removing`, `Executing uninstall command`, `Could not list a folder`, `A save location is the install folder itself` say `<path>`; `Kept N save folder(s)` drops its list | `e2fe3d334f` |
| `gog-lifecycle-refuses-an-app-in-flight` | none recorded (`every_lifecycle_op_refuses_an_app_in_flight`) | each of the four ops claims the app's abort id and answers `<op>:already-running` | `2c76e4694d` |
| `gog-move-undoes-when-the-record-fails` | none recorded (`a_failed_record_moves_the_files_back_and_answers_an_error`) | the files go back through the same mover and the answer is an error | `bb21dd1ac2` |

Further quirks, kept as parity (no recorded case differs): a repair of a record with no `buildId` writes `-b=undefined` as the TS did; a `setup` that fails after a move rejects `gog_move_install:failed` with the files moved and the record written; a re-import whose install info cannot be had answers success and records nothing (filed as a todo, below).

## Deviations from Plan

**1. [Rule 3 - Blocking] The scaffold reads `RunnerHost` in an arm's own text**
- **Found during:** Task 2 (`scaffold`: `each_slices_route_arms_equal_its_lists_and_its_host_ops`)
- **Issue:** an arm counts as decoding a host only when `RunnerHost` appears before its first `(op, args)`; the new arms called helper decoders with the host hidden in their return type.
- **Fix:** each arm annotates its bindings with the type (`let (app, host): (String, RunnerHost) = ...`).
- **Files modified:** `src/game/mod.rs`. **Commit:** `1cc8bd14a5`.

**2. [Rule 1 - Bug] The library lookups must find a persisted entry**
- **Found during:** Task 2 (`recording_a_path_for_an_unknown_or_uninstalled_game...`, `a_mac_install_path_is_completed...`)
- **Issue:** the first draft read only the in-memory library map, which is filled by `init`; an op over a context that has not run it found no game.
- **Fix:** `overlay::game_info` (the in-memory entry, else the persisted one) in `import_into_library` and `record_install_path`.
- **Commit:** `1cc8bd14a5`.

**3. [Rule 3 - Blocking] The replay's rig needed more than the plan listed**
- The canonical profile root (the guard answers canonical paths and a recording's placeholders must map back to them), backslash forms in `Roots::normalise` (a setup step and the Windows mover write the whole destination with Windows separators), a seed table for the files the oracle's uninstall rig wrote (the recording's `disk.install` is what was left), a headless engine for `noticeThrows` (no UI to show the notice on), the declined launch's stderr length read from the recorded line, an `imports` folder for the import cases (a folder that is there), the destination folder a fake move would have made, and `gogSaves` in the game's settings. All in `tests/install_golden/mod.rs` and `golden_install.rs`. **Commit:** `d72f6c188d`.

**4. [Decision] `uninstall` and `move_install` take no `host`**
- The plan's `uninstall(ctx, host, app, ...)` would carry a parameter nothing reads (clippy); the ops still decode the host (a runner-host op) and build the Wine and elevation ports from it.

**5. [Decision] A failed `winepath` does not stop an uninstall**
- Off Windows the TS asked for the install folder's Wine path and used it only for the Windows run's `/dir`; here a failed answer ends nothing (the folder is used as it is). No recorded case fails it.

**6. [Commit atomicity] Task 1's commit state**
- The Task 1 commit (`05578af269`) was cut from a trimmed `mod.rs` and `lifecycle_stub.rs` (the Task 2 declarations and tests removed); `cargo clippy -D warnings` over the library, `lifecycle_stub` and `scaffold`, and `cargo fmt --check` ran clean at that state, and the six Task 1 tests passed in the combined tree before the cut. The tests of the trimmed state were not run on their own.

## Known Stubs

None. The five ops are complete over their ports; what runs on a real machine is the Phase 99 / live gate's (below).

## Threat Flags

None beyond the plan's register: T-92-124 (`check_removal` then `remove_tree`, the pre-check first, a null census refuses: `lifecycle_stub.rs` and the safety facet of every replayed case), T-92-125 (the record before any join, `lexical_check`, the manifest unlinked only as a file), T-92-126 (`unins000.exe` only when present, 92-16's pinned step, the notice first), T-92-127 (`<path>` in the lines; `pw-PLANTED-23` only after `--password`), T-92-128 (the claim and the shutdown token: `shutdown_repair_stub.rs`), T-92-129 (the claim: `every_lifecycle_op_refuses_an_app_in_flight`), T-92-130 (the product-id check before any record write).

## Owed forward

- "92-26: `GogHooks::force_uninstall` calls `game::uninstall::force_uninstall(ctx, app)` (`Err` -> `HookError`) and adds no installed-list logic."
- "92.1: the facade passes `removal` (`collectKnownInstalls`, `protectedRootsFor`, `titleForKnownKey` per key) into `gog_uninstall` and `gog_move_install` until 92.2's census; runs `removeShortcuts`/`removeNonSteamGame` after a done uninstall and `addShortcuts` after a good import; hands an import's `redistQueue` element to the download queue; moves the five ops to `ops` when they gain channels."
- "92.2: the Rust census replaces `removal.knownInstalls` and `knownTitles`."

Also owed, from this plan's own findings:

- **92.1 (the shims):** `gog_uninstall` is `[appName, {shouldRemovePrefix?}, {knownInstalls: [{key, path}] | null, protectedRoots?: [..], knownTitles?: {key: title}}, host]` and answers `{stdout, stderr, refused?: true | failed?: true}`; a refusal is the answer with `removalRefusedNotice` already sent, so the shim must not send a second notice. Its rejections are the fixed `gog_uninstall:failed` (not installed, a record with no folder, an elevated launch that could not start), `:already-running`, `:bad-args` and `:shutdown`. `gog_move_install` is `[appName, newInstallPath, removal, host]`, answers `{status: 'done' | 'error', error?}` and rejects `:failed` (a setup that failed after the move), `:could-not-start`, `:already-running`, `:bad-args`, `:shutdown`. `gog_repair` answers the run's `{stdout, stderr, fullCommand, error?, abort?}` (or `{stderr, stdout}` with no credentials) and rejects `:already-running`, `:bad-args`, `:shutdown`. `gog_import` answers the same plus `redistQueue?`, with an `error` for a refused or failed import, and rejects `:bad-args` (a folder that is not an absolute path without a dot segment), `:failed` (a `null` answer from gogdl), `:already-running`, `:shutdown`. `gog_force_uninstall` is `[appName]` and answers `null`.
- **Todos filed (the todo gate passes):** `2026-12-13-gog-import-answers-done-when-the-install-info-is-unavailable` (medium, code) and `2026-12-13-gog-running-elevated-log-line-names-the-folders` (minor, windows; `elevation.rs`'s `Running elevated <program> <args>` line is 92-16's and names the install and support folders; the `uninstall--win32--` and `move--win32--` goldens replay it verbatim, so `gog-uninstall-logs-name-no-path` did not touch it).
- **Phase 99 (the first run on a machine):** nothing here ran a real rsync, robocopy, `unins000.exe`, Wine prefix or UAC prompt: the process answers, the elevated launches and the Wine calls are scripted from the recordings; the guard's deletes ran for real over a fake profile only.

## Self-Check: PASSED

The nine created and five modified files exist, and the six commits (`05578af269`, `1cc8bd14a5`, `d72f6c188d`, `e2fe3d334f`, `2c76e4694d`, `bb21dd1ac2`) are ancestors of HEAD. The acceptance greps hold: two `"gog_(uninstall|force_uninstall)" =>` and three `"gog_(repair|import|move_install)" =>` arms in `game/mod.rs`, none of `remove_dir_all`, `Command::new`, `libc::kill`, `std::env` or `tokio::spawn(` outside comments in the five source files, no `unins[0-9]` in `uninstall.rs` or `keep_saves.rs`, `Refusing to import: the chosen folder contains GOG product` in `import.rs`, `claim_abort_id` in `uninstall.rs`, three `fix(92-23):` commits each naming `deltas.json`, `cargo test -p gamelib-gog --test shutdown_repair_stub` reporting 1 passed, and the five named keys in `deltas.json` and `golden_install.rs`. No 92-23 commit touches `lib.rs`, `ctx.rs`, `Cargo.toml`, `testing.rs` or the TS. `cargo clippy -p gamelib-gog --all-targets --all-features --no-deps -- -D warnings` and `cargo fmt --check -p gamelib-gog` are clean; `deltas.json` and every `.planning` file are prettier-ignored, so no `prettier --check` was run. STATE.md was not touched (the concurrent session owns its position fields); ROADMAP.md got the `92-23-PLAN.md` line and the 23/26 count by hand, and the collective `92-02..92-26` line stays unticked. `graphify update .` ran.
