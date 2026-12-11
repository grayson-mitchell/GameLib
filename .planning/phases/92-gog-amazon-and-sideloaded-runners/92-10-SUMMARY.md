---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 10
subsystem: testing
tags: [jest, oracle, golden, gogdl, launch, comet, redmod, hooks, launchManagerCall, d-13]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-05 (the leak gate gogFixtureRedaction and the prettier-ignore on the goldens); 92-06 (the gogOracle harness: withGogOracleProfile, scripted runner, scripted HTTP, golden and manifest helpers)"
provides:
  - "launchRig.ts: withGogLaunchRig over the real GOGGame.launch (answerFunnelHook, registerLaunchManagerHooks, the real buildLaunchHooks), plus the token guard"
  - "launch.oracle.test.ts: the golden/launch recorder (LAUNCH_FLOOR 56)"
  - "hooks.oracle.test.ts: the golden/hooks recorder (HOOKS_FLOOR 29)"
  - "golden/launch: 56 cases, MANIFEST.json { count: 56, floor: 56 }, deltas.json {}"
  - "golden/hooks: 29 cases, MANIFEST.json { count: 29, floor: 29 }, deltas.json {}"
affects: [92-24, 92-26, 92.1]

actuals:
  tokens: 119800   # chars/4 over the added lines of the three task commits (479378 chars; the 85 goldens are most of it)
  tasks: 3
  # MEASURED: `git rev-list --count plan_head_before..HEAD` reads 3, and all three are 92-10 commits.
  commits: 3
plan_head_before: e1533fb9c495a5b58ec5a92b176ec51161e7d44c
plan_head_after: 643582145b2668cc4d7c2540a2dc39ee3c25649f

tech-stack:
  added: []
  patterns:
    - "The family helper is a file of its own (gogOracle/launchRig.ts, the legendary launchRig precedent): harness.ts is untouched, and the rig's `golden(meta)` assembles the one body shape both oracle files write"
    - "Every spy records and passes through or answers a seam: logger (the four levels, logLine, enqueueLogEntry, flushLogForwarder, getRunnerLogWriter for comet), the five gog stores' writes, callRunner order, deps.requestRustInvoke, i18next `t` (a real English translator), raiseMainWindowForInAppDialog. No jest.mock"
    - "Isolation: PATH is an empty folder of the profile and GAMEID is removed for the length of a case; each runner call's env keeps only the pairs that differ from the case-start process.env"
    - "A token cut in two by comet's chunking is written as `<TOKEN:0-10>` and `<TOKEN:10->` (the cut position), so a golden shows the leak without carrying a token"

key-files:
  created:
    - src/backend/testUtils/gogOracle/launchRig.ts
    - src/backend/storeManagers/gog/__tests__/oracle/launch.oracle.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/hooks.oracle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/launch/ (56 cases, MANIFEST.json, deltas.json)
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/hooks/ (29 cases, MANIFEST.json, deltas.json)
  modified: []

key-decisions:
  - "The golden shape is { family, case, platform, entry, input, reply, runnerCalls, delivered, result: { returned, execResults }, rust, http, threw, replyNote, launcherCalls, wineCommands, spawnAsync, comet: { spawn, lines, unregister, kill, writer }, statusUpdates, dialogs, bus, logs, writerLines, storeWrites, timeline }, the same for both families; golden/hooks sets entry `launchManagerCall <op>` and input `{ op, payload, ... }`"
  - "A runner call's commandParts start `--auth-config-path <file>` and then the subcommand, so the launch subcommand is commandParts[2], not [0]"
  - "Comet's credentials come from a synthetic gogdl auth reply carrying two sentinel tokens (92-07 owns the real transcripts); guardTokens writes them <TOKEN> in the comet argv, that reply, what it settled and delivered, and the scripted comet chunks, and throws `token leaked into <field>` anywhere else"
  - "wine_settings_write has no case: its payload names no runner, so it is not a GOG op of the wire"

patterns-established:
  - "Case ids are <family prefix>--<platform>--<variant>: launch--, cyberpunk--, redmod-list--, redmod-config-- and setup-- in golden/launch; <op>--<platform>--<variant> in golden/hooks"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan records two golden families and does not close it

duration: 20min  # by commit clocks, the three task commits at 08:40, 08:45 and 08:51 on 2026-12-12
completed: 2026-12-12
---

# Phase 92 Plan 10: golden/launch and golden/hooks Summary

**golden/launch records 56 cases of the deployed `GOGGame.launch` (the gogdl launch argv and its exe precedence, wine flags on three platforms, every failure path, comet's start, skip rules, redaction and kill order, REDmod deploy, list and config, and the setup-required prepare) and golden/hooks records 29 cases of each GOG op's answer on the `launchManagerCall` wire, byte-stable and leak-clean, for 92-24 and 92-26 to replay.**

## What was built

- `gogOracle/launchRig.ts` (`withGogLaunchRig`, `guardTokens`) runs each case over `withGogOracleProfile` and reaches the real `GOGGame.launch` the way production does: `answerFunnelHook` for `launch`, and the handler `registerLaunchManagerHooks` registers (over a recording ipc with only `handle`) for every op. The launcher's seven steps, the process runner (comet), `commandRunner.getWinePath` and `runWineCommand`, and `spawnAsync` are call-recording fakes; the gogdl calls and HTTP go through the harness's scripted transport. For a setup case `prepareWineLaunch` is the real adapter over scripted begin and finish replies, so the real `buildLaunchHooks(deps).gog.prepareLaunch` (gogSetup, then `launching`) runs.
- `launch.oracle.test.ts` and `hooks.oracle.test.ts` each hold their cases, the floor beside the comparison, the empty-list test, the platform-in-id test, and the token guard's self-tests. `GAMELIB_WRITE_GOG_GOLDEN=1` writes; the default compares; a second write run is byte-identical.
- Replies (D-05): every reply is built in the test and labelled synthetic with a `replyNote`. 92-07 (same wave) owns the real launch and comet transcripts.

## Case ids

**golden/launch (56)**

- argv (12): `launch--darwin--{native, alt-exe, target-exe, known-fix-exe, alt-exe-beats-target-exe-and-known-fix, target-exe-beats-known-fix, known-fix-args-dash-dropped, known-fix-bad-shape, basic-parameters, basic-parameters-without-type, alt-exe-option-ignores-parameters, launcher-args-and-caller-args}` (`native` is the tracer)
- wine flags (13): `launch--darwin--{crossover, toolkit, old-quoted-wine-bin}`, `launch--linux--{native, wine, wine-with-wrappers, wine-env-merge, proton, proton-umu, proton-umu-disabled}`, `launch--win32--{native, wrappers-on-native}`
- failures (7): `launch--darwin--{install-folder-missing, no-install-platform, prepare-fails, wine-prepare-fails, wine-prepare-fails-without-reason, runner-error, aborted}`
- comet (12): `launch--darwin--{comet-started, comet-skip-no-username, comet-skip-support-off, comet-skip-no-credentials, comet-skip-partial-credentials, comet-redacts-token-substrings, comet-token-split-across-chunks, comet-killed-after-runner-error, comet-killed-after-abort, comet-runner-throws, comet-alt-bin, comet-disable-logs}`
- REDmod (11): `cyberpunk--darwin--{mods-disabled, mods-enabled-no-redmod-folder, redmod-deploy, redmod-none-selected-loads-all, redmod-stderr-success-quirk}`, `cyberpunk--win32--redmod-deploy`, `redmod-list--darwin--{not-installed, no-mods-folder, mixed}`, `redmod-config--darwin--{installed, not-installed}`
- setup-required (2): `setup--darwin--{prefix-updated, engine-refused}`

**golden/hooks (29)**

- `launch_facts--` (7): `darwin--{osx-native, windows-install, global-flags-on, cli-no-gui}`, `linux--{linux-native, windows-install}`, `win32--windows-install`
- `game_title--darwin--{installed, unknown-app}`; `launch--darwin--{launched, log-handed-off, exception}`
- `sync_saves--darwin--{no-gog-saves, download, upload, throws-download, throws-upload}`
- `set_presence--darwin--{posted, presence-disabled}`, `clear_presence--darwin--posted`
- `update_gog_playtime--darwin--{posted, under-a-minute, offline-queued, post-failed-queued, no-user-data}`
- `force_uninstall--darwin--installed`, `persist_bottle_wine_version--darwin--gog-has-none`, `refusal--darwin--{forged-payload, unknown-op}`

Floors: `LAUNCH_FLOOR = 56` and `HOOKS_FLOOR = 29` in the test files, the same in each `MANIFEST.json`. Both `deltas.json` are `{}` (nothing writes it for a person here, so each was created as `{}`).

## Quirks recorded as-is (D-13), owed to 92-24

Each is `input.quirk` on its case; none has a `deltas.json` entry yet.

- (a) `cyberpunk--darwin--redmod-stderr-success-quirk`: stderr containing `deploy has succeeded` shows "Mod deploy failed" and the launch answers `launched: true` with no gogdl call.
- (b) `launch--darwin--comet-token-split-across-chunks`: comet output is redacted per chunk, so a token cut in two reaches the comet log as `access=<TOKEN:0-10>` and `<TOKEN:10-> end`. The marker `<TOKEN:a-b>` is the range of the sentinel token, never the token.
- (c) `launch--darwin--comet-runner-throws`: the game call rejects, the funnel answers `launched: false`, and comet is neither unregistered nor killed (`comet.unregister` and `comet.kill` both false). The auth call runs through the same `runRunnerCommand`, so the case rejects only `launch` with a delegating spy rather than `mockRejectedValueOnce`.
- (d) `cyberpunk--darwin--redmod-none-selected-loads-all`: "No mods selected to load, loading all in alphabetic order" is logged with no GOG prefix (`prefix: null` in `logs`), and the deploy stdout goes to gamelib.log at Info, the next `logs` entry (`prefix: Gog`).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The answer was not path-normalised**
- **Found during:** Task 3 (the compare run failed on `launch_facts`, whose answer carries the install path)
- **Issue:** `golden()` wrote `result.returned` as the op answered, so the profile path (`/var/folders/.../gamelib-gog-oracle-*`) reached the golden. No Task 1 or 2 golden was affected: their answers are `{ launched, rotated }`.
- **Fix:** `result.returned` goes through `profile.normaliseValue`. The hooks goldens were recorded only after the fix.
- **Files modified:** src/backend/testUtils/gogOracle/launchRig.ts
- **Commit:** 643582145b

### Plan wording that did not match HEAD

- **`commandParts[0]` is `--auth-config-path`.** The acceptance line "commandParts[0] launch" reads the subcommand at index 2 (`--auth-config-path <file>` comes first, as in every `golden/runner` case). Checked there; the argv ends `1000000001`, `--platform`, `osx` with no `--wine` or `--override-exe`.
- **`launcher` has a seventh step.** The six steps of the plan, plus `verifyWinePrefix`: the setup path the real gog `prepareLaunch` hook runs (`collectGogSetupSteps`) calls it.
- **`http` joined the golden shape in Task 3.** The hooks goldens carry the presence and playtime POSTs, so the shared body gained `http` and the 56 launch goldens were re-recorded with `http: []`. Nothing else in them changed.
- **`update_gog_playtime` has no rejecting TS path**, as the plan expected: a failed post is queued and logged and the op answers `true`; `post-failed-queued` and `offline-queued` pin that.
- **`wine_settings_write` has no case.** Its payload has no runner, so it is not a GOG op; 92-26's generic funnel owns it.

## Harness additions

None. `harness.ts`, `.prettierignore`, `package.json` and `knip.jsonc` are untouched (`git status --porcelain` on them is empty).

## Authentication Gates

None.

## Known Stubs

None. Every reply is a labelled synthetic answer by design (D-05), not a stub that blocks the plan's goal.

## Threat Flags

None. No file adds a network endpoint, an auth path or a file-access pattern outside the plan's threat model.

## Observations for later plans

- A launch with a stored user asks gogdl for credentials before comet starts: the timeline reads `runner auth`, `comet spawn gog-comet`, `runner launch`, `comet unregister`, `comet kill`.
- The Linux umu wrapper is the profile's `defaultUmuPath` (`<TOOLS>/runtimes/umu/umu_run.py`); without a wrapper the proton wrapper starts with a space (`' "<bin>" waitforexitandrun'`), recorded as the TS builds it.
- `wine-prepare-fails-without-reason` writes the log line `Launch aborted: undefined` and shows no dialog.
- The `post-failed-queued` debug line (`e.toJSON()`) reads `[object Object]` in `logs`: the recorder joins non-string parts, which keeps the request's bearer header out of the golden.
- `gogFixtureRedaction.test.ts` `FILES_FLOOR` is stale at 101 while the tree holds 336 files. The file is not in this plan's `files_modified`, so it is left alone; a plan that owns it should raise it.

## Owed forward

- 92-24 and 92-26: replay golden/launch (92-24) and golden/hooks (92-26) with `compared N floor N`; leave the `MANIFEST.json` floors alone.
- 92-24: fix (a) the REDmod success check, (b) cross-chunk comet redaction, (c) killing comet on every runner outcome (D-17), each in its own commit with a `deltas.json` entry; (d) per D-13.
- 92-12: presence, playtime and save-sync internals stay in their families; golden/hooks pins only the hook answers.
- 92.1 deletes `gogOracle/launchRig.ts` with `gogOracle/`.

## Self-Check: PASSED

- FOUND: src/backend/testUtils/gogOracle/launchRig.ts, launch.oracle.test.ts, hooks.oracle.test.ts, golden/launch (56 cases), golden/hooks (29 cases)
- FOUND commits: b940c2ed66, 3f1cfc96c1, 643582145b
- jest on the oracle folder, the harness self-test and gogFixtureRedaction: 326 passed; a second write run is byte-identical; `pnpm codecheck`, `pnpm find-deadcode`, eslint and `prettier --check` on the three source files are clean
