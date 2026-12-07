---
created: 2026-11-25T16:00:00.000Z
title: "The `Launching <title>:` command line logs the full environment and the raw home path"
area: logging
files:
  - src/backend/commandRunner.ts:468 (the `${logMessagePrefix}:` line written with `safeCommand`)
  - src/backend/storeManagers/legendary/games.ts:1152 (the `Launching <title>` prefix)
  - src/backend/storeManagers/gog/games.ts:946 (the same prefix)
  - src/backend/storeManagers/nile/games.ts:510 (the same prefix)
severity: medium
platform: any
ready: code
---

## Problem

Observation O1 from the 87-69 re-run 1 gate (2026-11-24). The launcher's `[Legendary] Launching <title>:` line, written by
`commandRunner.ts` through `getRunnerCallWithoutCredentials` and `logger.logInfo([prefix, safeCommand], ...)`, carries the
whole launch environment and the command, including the operator's raw home path and the pinned-engine paths. Across the 8
archived logs the line matched 2 times, one of them the same line duplicated through the `.old` copy.

The 87-61 redactor that rewrites engine-origin lines (home as `~`, no account name, no token, no full argument line) lives in
the Rust shell's `ShellEngineLog`. It does not reach this TypeScript line, so this is the one place in `gamelib.log` where a
launch writes the home path unredacted. The line is launcher-origin and predates Phase 87, so it sat outside re-run 1 item 2's
engine-origin contract, and the gate scored item 2 by excluding it.

The Phase 88 launch port moves launch into Rust: that is the natural place to write this line through the same redaction
(home as `~`, no full argument line, no environment dump) instead of carrying the TypeScript behaviour across.

## Not fixed in Phase 87

The user decided on 2026-11-25 that O1 to O3 are observations, not findings against the re-run items, so this is tracked here
and not planned in Phase 87.

## To do

Write the launch command line through the engine log's redaction, or redact it in `commandRunner.ts` before `logInfo`: home
path as `~`, the environment omitted or its values dropped, and no full argument line. Cover it with a test that fails on the
raw home path. Check the three store prefixes (legendary, gog, nile) and any other `logMessagePrefix` caller.

## Resolution (2026-11-29)

Fixed in quick 261129-21r, in two commits.

**Where the line is now.** `commandRunner.ts` was deleted in 88.2-24 (`686537757`), so the TS side needed no change. The
line is written by `call_runner` in `gamelib-launch` (`src-tauri/crates/gamelib-launch/src/runner/call_runner.rs`).
Quick 261127-u6h had already dropped the env values (names only) and reduced each whole-element absolute path to its
file name.

**What was still wrong.** Two of this todo's demands were unmet. The full argument line was still written. And a home
path embedded inside one argv element still reached `gamelib.log`: u6h reduces one whole element at a time, and the
Proton and umu `--wrapper` value that `getWineFlags` builds is a single element, `"<home>/.../proton" waitforexitandrun`,
which opens with a quote and so is not a path to that reduction. Launcher arguments the user types (`-- ...`) are the
same class.

**The fix.**

- Every game-class run (a launch) now writes `<runner file name> args=<redacted N>` plus ` (env: NAME, NAME)` in its
  `<prefix>:`, `Abort command` and `Error running command` lines, from `launch_log_command`. N is the count of
  non-empty caller parts. This is the 87-61 engine-log redactor's rule-4 shape (`engine_log.rs`
  `EngineLineRedactor::redact`), so a launch line reads like an engine line.
- The sideload Wine launch (game class) writes `Running Wine command: args=<redacted N>`, N being the parts the command
  builder logged, the Proton verb included.

**The home rule.** The todo asks for the home path as `~`. It is met by absence, which is stronger: no argument text is
left, the runner is a file name, the env is names, and a game-class error text is a fixed string (`Process exited with
code N`, `Process terminated with signal X`, `spawn <program>: <os error>` with the program reduced), so there is nothing
to render as `~`. The 87-61 account-name rule was not borrowed on purpose: the prefix carries a game title, and a
whole-word account rule could rewrite it (an account `max` would turn `Max Payne` into `<user> Payne`).

**Callers checked.**

- The five game-class callers (`spawnClass: 'game'`): `legendary/games.ts:1159`, `gog/games.ts:1003`,
  `nile/games.ts:516`, `storeManagerCommon/games.ts:188` (the sideload Wine path, through `run_wine_command`, which
  ignores `logMessagePrefix` and writes its own `Running Wine command:` line) and `storeManagerCommon/games.ts:230` (the
  sideload runner launch).
- The helper-class `logMessagePrefix` callers keep u6h's form, because they are not launches: legendary (`Updating`,
  `Installing`, `Uninstalling`, `Repairing`, `Syncing saves for`, `Checking for game updates`, `Logging in`,
  `Logging out`, the six EOS Overlay prefixes); gog (`Importing`, `Installing`, `Repairing`, `Syncing saves for`,
  `Updating`, `Getting data of`, `Getting game metadata`, `GOG REDIST:`); nile (`Importing`, `Installing`, `Repairing`,
  `Uninstalling`, `Updating`); `save_sync.ts` `Getting default save path`; and `signInProbe/runnerProbes.ts`
  `Sign-in probe`.

**What is unchanged.**

- The per-game log writers' header and the result's `fullCommand`, `error` and `stderr` keep the full credential-free
  text, where the user expects it (u6h's decision), and the Wine writers' `Wine Command:` header too.
- Helper-class lines can still carry a path embedded inside one element (u6h's recorded follow-up).
- The IN-04 redaction gap belonged to quick 261129-21u and is closed there.

**The tests.**

- `a_launch_writes_no_home_path_argument_or_env_value_to_the_general_log` in `tests/stub_game.rs` runs a real game-class
  call on a FakeHome with a home-rooted Proton-shaped `--wrapper` element and a home-rooted env value. It failed at the
  old code (`a general (gamelib.log) line carries "C:/Users/.../stub-game-launch-form-...": "Launching Example:
  gamelib-launch-stub-game.exe exit --code <redacted> --no-wine --wrapper ""C:/Users/.../proton" waitforexitandrun"
  ..."`) and passes now. Reverting the game branch fails it again.
- The named delta `general-log-launch-form` in `golden/runner/deltas.json` and `golden/wine_launch/deltas.json`, with the
  expected lines derived by `tests/log_oracle/mod.rs` from the case input, never from the production code. The counts
  are pinned: 40 runner lines in the 24 `runner.call.launch` cases, and 10 `Running Wine command:` lines in the 10
  `runner.wine_command.launch` cases. No recorded golden file was edited.

**The fix commits, by subject** (this branch may be rebased on merge): "fix(quick-261129-21r): a game-class launch
writes no argument line, env value or home path to gamelib.log" and "fix(quick-261129-21r): the sideload Wine launch
line writes no argument line either".

No live-app run was made.
