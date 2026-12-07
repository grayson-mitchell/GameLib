---
created: 2026-11-25T12:00:00.000Z
title: "An unbalanced quote in a wrapper option's args or gamescope additional options throws shlex's raw error"
area: launch
files:
  - src/backend/launcher.ts:1562-1588 (setupWrappers splits each wrapper entry's args with shlex.split, no guard)
  - src/backend/storeManagers/legendary/games.ts:1039 (the caller; gog, nile and storeManagerCommon call it the same way)
  - src/backend/gamescopeCommand.ts:68 (buildGameScopeCommand splits additionalOptions with the same shlex.split, no guard)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/expected/shlex-split-unterminated-double-quote/result.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/gamescope/expected/cmd-pairwise-*/result.json (the rows whose additionalOptions is unterminated record { error })
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.1-01 builders golden (`shlex-split-unterminated-*`, `wrappers-pairwise-*` rows with an
unterminated quote; D-20: kept as recorded, not fixed there). `shlex.split('FOO="a b')` throws
`Got EOF while in a quoted string`, and `setupWrappers` lets it propagate, so a user who types an unbalanced
quote into a wrapper option's arguments gets a launch that fails with shlex's own message and no hint of
which setting caused it. `buildGameScopeCommand` does the same with the gamescope "additional options" text
(`cmd-pairwise-*` rows with an unterminated quote record `{ error }` in `golden/gamescope`).

## Solution

Not part of the port. Once the Rust `setupWrappers` replays the golden, decide the behaviour (skip the
entry and warn, or fail the launch with a message naming the wrapper setting) as one deliberate change with
a `deltas.json` entry.

## Resolution (quick 261129-adw, 2026-11-29)

**Cause.** `setupWrappers` and `buildGameScopeCommand` let npm shlex's error escape. The Rust port kept it on purpose
(D-20), and the 88.1-01 goldens recorded it.

**Decision.** Fail the launch with the setting named; do not skip the entry and warn. A user who configured a wrapper
(`env`, `prime-run`, `taskset`, a capture hook) or gamescope flags expects them applied. Running the game without them
silently changes what runs, and a warning would land only in a log. Failing is what the code did already, so no launch
that worked changes: the message gets a name, and it arrives through the `failureReason` channel every manager already
shows as a "Launch aborted" dialog.

**Change.** `UnreadableSetting` in `builders/wrappers.rs` with two fixed message templates (the 1-based wrapper command
row or the Gamescope additional options, plus an unterminated quote or a lone trailing backslash; never the typed text
or the exe path). `check_wrapper_options` and `setup_wrappers` share one per-entry split helper, so the row numbers
agree. `prepareLaunch` refuses a wrapper list that does not split on every platform (before the non-Linux return) and
answers gamescope options that do not split as a refusal reply on Linux, where it used to return `Err`. The
`launch_setup_wrappers` op rejects with `launch_setup_wrappers:` plus the named message.

**Golden.** 3 `golden/builders` replace deltas (`wrappers-pairwise-010`, `-012`, `-018`) and 6 `golden/gamescope`
replace deltas (`cmd-pairwise-004`, `-006`, `-009`, `-016`, `-019`, `-022`). The `shlex-split-*` rows are unchanged,
because `split` itself is unchanged.

**TS side.** The `files:` paths `launcher.ts` and `gamescopeCommand.ts` were deleted in 88.3-17 (`6a42fbb6e`). The one TS
change is in the sideload `launchGame` (`storeManagerCommon/games.ts`): it now reads the `prepareLaunch` refusal before
it calls `prepareWineLaunch` and `setupWrappers`, because it used to call `setupWrappers` first and the named rejection
would have reached the funnel's catch with no dialog. Side effect: a refused sideload launch, such as a missing GameMode
binary, no longer runs `prepareWineLaunch` before it aborts. Legendary, gog and nile already returned before
`setupWrappers`.

**Not changed.** The same raw-shlex throw still applies to a game's launcher arguments (`launcherArgs`), split in TS by
`runnerLaunchArgv.ts`, `storeManagerCommon/games.ts` and `gog/games.ts`. That is a different setting, so it is left for
its own todo.

**Verified.** On the Windows host, after commits `335152a7c`, `ad2a04dda` and `93922e677`: the whole gamelib-launch
crate 0 failed (lib 185 passed; `golden_builders` 5 passed with all 9 deltas used; `golden_launch` and `stub_gamescope`
are POSIX-gated and run nothing on Windows), `gamelib-shell` `launch_dispatch` 66 passed, `cargo fmt --check` and
`cargo clippy --all-targets -D warnings` clean for gamelib-launch, `pnpm codecheck` clean, prettier and eslint (0
errors) clean on `games.ts`. `golden_launch` and `stub_gamescope` still owe a Linux CI run.
