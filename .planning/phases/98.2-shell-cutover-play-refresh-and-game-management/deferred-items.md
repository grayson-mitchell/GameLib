# Phase 98.2 deferred items

## From 98.2-01 (2026-12-19)

Code left unreachable by the retirement of the launch hook channel. None of it was in the plan's files.

- `src-tauri/crates/gamelib-launch/src/funnel/run.rs`: the `sidecar_lost` path (a launch hook answering
  `HookError("sidecar")`, then skipping the presence clear and the GOG playtime post). No hook answers `sidecar` now.
- `src/backend/logger/targetWriter.ts`: the `rotationOwed` option, `rotationClaimed` and the "return the rotation to the
  funnel" branch have no production caller; only `targetWriter.test.ts` reaches them.
- `src-tauri/crates/gamelib-nile/src/launch/hooks.rs` and `gamelib-sideload/src/launch/hooks.rs`: `answer` and
  `hook_refusal` (the port of the TS frame handler) are called only by each crate's `golden_hooks.rs` replay.

## From 98.2-02 (2026-12-19)

Code left without a production caller by the retirement of the runner-call path and the six library and known-fix
channels. None of it was in the plan's files.

- `src/backend/logger/index.ts`: `getRunnerLogWriter` (and its `runnerLogWriters` map) had one production caller, the
  boot wiring of the adapter's `callRunner`. Only tests reach it now (`loggerWriters.test.ts`, and the Steam bottle tests
  that mock or spy it).
- `src-tauri/crates/gamelib-launch`: the `launch_runner_call` op (dispatched by name) is now reached only by the shell's
  kill, abort and tracked-kill tests (`launch_dispatch.rs`), `bin/stub_game.rs` and the crate's own tests.

## From 98.2-03 (2026-12-19)

Rust removals that still build their own short protected-root list. 98.2-03 routed the download host's two cancel
deletes through `protected_roots_now`; these were not in the plan's files. Each deletes GameLib's own data under a trust
root, so the list is a second anchor there, not the only one. The plan's must-have "every Rust removal that builds its
own protected roots uses that one function" is therefore met for the shell's download deletes, not for these.

- `gamelib-engine`: `bottles/lifecycle.rs` `remove_created_bottle_dir` and `fallback/prune.rs` `remove_guarded` pass the
  home folder only. Measured: with `defaultInstallPath` naming the target, both still delete it.
- `gamelib-wine`: `runtimes.rs` and `manager/mod.rs` `remove_guarded` pass home, app folder and tools folder.
- `gamelib-knownfix`: `overlay/install.rs` passes its own `protected` list.
- Not audited for this: the trust-rooted deletes in `gamelib-shortcuts` (`remove.rs`, `steam/art.rs`) and
  `gamelib-steambridge` `clone/fs.rs`.

Fixed in the 98.2 review fix for `gamelib-engine`, `gamelib-wine` and `gamelib-knownfix`: all their removals ask
`gamelib_engine::config::protected_roots`, the shell's list (wine and knownfix add the tools folder). The
`gamelib-shortcuts` and `gamelib-steambridge` deletes named above are still not audited.

## From 98.2-20 (2026-12-20)

The source check a runner move makes before any file is moved (`gamelib-launch` `move_install.rs`, `source_refusal`)
asks about protected folders and about the destination. It does not ask about the other installs: a recorded install
path that holds another game's folder is still moved whole, that game's files included, and only the delete afterwards
refuses. Nothing is deleted, but the other game's record then points at a folder that moved. Refusing such a source needs
a decision on an unreadable census, which today refuses the delete only.

Fixed in the 98.2 review fix (T-98.2-40): such a source is now refused before the move starts; an unreadable census
still refuses the delete only.

`steamsvc_dispatch.rs` still has its own Rust copy of the macOS arch check for the Refresh path, beside
`gamelib_app::install_reconcile` (noted by 98.2-17). 98.2-20 did not touch that file.

`verifyMacArchGroundTruth` (`steam/library/macArch.ts`) has had no production caller since 98.2-20: its one caller was
`installReconcile.ts`, and the shell runs the same check (`gamelib_app::install_reconcile`, `verify_flipped_native`).
It, its tests, the `check` and `verdict` ops of `steamlibMacArch` and the sidecar's `steampoll_mac_arch_verdict` wire
are left for 98.3, which the schedule already names for the Mac arch shim.

`init()` of the Steam library manager is kept (the `LibraryManager` interface requires it) with only the startup
auth-trigger note; nothing in production calls it.

## From 98.2-24 (2026-12-20)

`appState.relaunch()` (`src/backend/host/appState.ts`), its relaunch latch and the `app_relaunch` `rustInvoke` wire have
had no production caller since 98.2-24: the TS `resetHeroic` was the last one. The native reset restarts through the
router's `AppOp::Relaunch`. They and their `lifecycleStub` cases are left for the app-shell cutover (98.4).

`guardedRemoveTree` and `removeTree` (`safety/rustSafety.ts`), `pushRemovalRefusal` (`safety/refusal.ts`) and
`titleForKnownKey` (`safety/knownInstalls.ts`) have had no production caller since the same plan; only their tests, the
fake safety Rust and the known-installs oracle use them. `pnpm find-deadcode` passes. They go with the TS safety layer.

## From 98.2-25 (2026-12-20)

`gamelib-depot/tests/fetch.rs` has two tests that fail when the build folder is large:
`a_long_outage_after_fetching_began_demotes_no_host` and
`errors_before_any_success_still_demote_a_dead_host_after_a_late_start`. Their outage window is 200 ms and it starts
before the process's first fetch, which takes longer as the folder holding the test binary fills. The same binary passes
when copied to an empty folder, and failed once of three runs when copied beside 215,000 empty files. After one full
test build `target/debug/deps` held 214,715 entries, 207,099 of them `*.rcgu.o` objects (macOS keeps them for debug
info). `gamelib-depot` is unchanged from `main`. Not fixed here. Two follow-ups: warm the HTTP client before the clock
starts in those tests, and stop keeping the objects (`split-debuginfo` or `debug` in the dev profile; neither was
tried).

## From the 98.2 review fix (2026-12-20)

WR-03, not fixed here (unchanged behaviour): quitting GameLib during a move or an uninstall ends it without asking.
`src/backend/quitHandler.ts` asks about the lock file, the download queue, bridge hosting and running games only. On quit
the shutdown token cancels the rsync or robocopy run, so the install is split between two folders while the library
records the old one. Since CR-01 GameLib holds a record of the unfinished move and the same move can be run again into
what it left (rsync and robocopy; not the `mv` fallback), but nothing tells the user. Todo:
`.planning/todos/pending/2026-12-20-quit-during-a-move-or-uninstall-does-not-ask.md`.

IN-01, deferred: the shell keeps no per-game in-flight set for `moveInstall` or `uninstall`
(`src-tauri/src/move_native.rs`, `src-tauri/src/uninstall_native.rs`), so only the game page stops two operations running
on one game. A second move of the same game to the same folder now passes the CR-01 check as that game's unfinished move,
so it runs beside the first, as it did before the fix. The fix is a refusal in the shell while another destructive
operation holds the same `<runner>:<appName>`.

Seen while fixing the move findings, not fixed:

- A move of a game that has an unfinished move to a different folder replaces the record. The files the first attempt
  left there are then neither refused back into nor listed anywhere.
- The `mv -f` fallback (no working rsync) cannot take up an interrupted move: it refuses any existing destination.
- From the code, not run: an Epic title with an installed DLC keeps its old folder after a move, because legendary
  records the DLC at the same install path and the old-folder delete reads that record as another install
  (`nested-known-install`). The DLC's record also keeps the old path. On Windows the old folder is then a full copy, so
  moving the game back into it is refused as occupied.
