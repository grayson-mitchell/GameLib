---
phase: 91-epic-legendary-runner
plan: 09
subsystem: testing
tags: [legendary, epic, oracle, golden, flows, install, update, repair, uninstall, import, sync-saves, move, rsync, robocopy, scripted-runner]

requires:
  - phase: 91-04
    provides: the real install, update, repair, uninstall, import, sync-saves, egl-sync and move transcripts and the info-json-installed capture
  - phase: 91-06
    provides: the oracle harness (withLegendaryOracleProfile, writeOrCompareGolden, syncManifest, writeOrCheckSeed, recordDelta) and the scripted runner, spawnAsync and rustInvoke
  - phase: 91-08
    provides: libraryRig (a real LegendaryLibraryManager over a seeded fake profile, recording calls, store writes, frontend messages, logs and state)
provides:
  - "src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts: the real LegendaryGame install, update, repair, uninstall, importGame, syncSaves, forceUninstall and LegendaryLibraryManager.toggleGamesSync over the scripted runner"
  - "golden/flows: 69 cases and 7 seeds, MANIFEST { count: 69, floor: 69 }, deltas.json with install-post-steps-run-in-ts"
  - "src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts: moveInstall over moveOnUnix and moveOnWindows with a scripted runner.run and spawnAsync"
  - "golden/move: 18 cases and 2 seeds, MANIFEST { count: 18, floor: 18 }"
  - "libraryRig gains settings, rustChannels, spawn, processRunner and bus options; scriptedRunner gains createScriptedProcessRunner"
affects: [91-14, 91-15, 91-16]

actuals:
  tokens: 131000
  tasks: 3
  commits: 3
plan_head_before: 47c2535e7fc92e666d06568d046072d92acea3a7
plan_head_after: be44c927fbc417ee366eb7c46d499d405979bec5

tech-stack:
  added: []
  patterns:
    - "a flow case is a FlowCase table row over a seed: the script (a runner step per subcommand), the settings, the spawn and process scripts and a run function; the golden records the input beside the rig's record so the Rust replay needs no TS"
    - "an abort is fired through the recording registry once the scripted runner has seen the call (abortWhileRunning), so the abort id and the abort branch are the real ones"
    - "a stand-in legendary writes its file effects after a run (afterEachLegendaryRun) and the write is recorded as legendaryWrites"
    - "the Windows manifests folder probe is a recorded spy on existsSync and mkdirSync for that one path: nothing is created on any host"
    - "the installer download is intercepted on the axios client with a request adapter that rejects (no network, no module mock)"

key-files:
  created:
    - src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/ (69 cases, MANIFEST.json, deltas.json, seed/)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/move/ (18 cases, MANIFEST.json, seed/)
  modified:
    - src/backend/testUtils/legendaryOracle/libraryRig.ts
    - src/backend/testUtils/legendaryOracle/scriptedRunner.ts
    - src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts

key-decisions:
  - "The MemoryError retry is recorded twice: over a synthetic copy of install-memory-error with exit 0 (the retry happens, the second run carries --max-shared-memory 5000), and over the committed exit-1 transcript (no retry). The runner replaces stderr with 'Process exited with code N' on a non-zero exit, so the retry can only fire on an exit-0 run"
  - "The installer download is recorded only on its failing branch (the HEAD request rejected before the wire) and the installer-already-present branch; a successful transfer goes through a third-party download client and is not recorded"
  - "The Windows manifests folder is probed with a recorded spy for that one path, never created: on a non-Windows host mkdirSync of 'C:\\ProgramData\\...' would make a folder named with backslashes in the cwd, and on a Windows host it would make the real folder"
  - "Seeds are synthetic and the title is the capture title's public name; a profile-dependent file (installed.json for a Mac install, the installer stand-in) is written by the case and recorded in input.setupFiles or legendaryWrites with its path normalised"
  - "Case ids follow flows--<flow>--<branch> and move--<os>--<branch>; the move os is mac, linux or windows (the unix path runs as mac, with one linux case)"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/flows: install (plain, settings, sdl, info run, MemoryError retry and no retry, abort, signal, error, shortcuts rejecting, third-party neither, the macOS post-steps, EA and Ubisoft on Windows and macOS), update, repair, uninstall (normal, error, abort, third-party), import, syncSaves, forceUninstall and toggleGamesSync, recorded from the real LegendaryGame and manager over the scripted runner, 69 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts (74 tests, compare mode; MANIFEST count 69 == floor 69, deltas.json holds install-post-steps-run-in-ts)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (the leak scan walks golden/flows and its seeds)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/move: moveInstall over rsync (gnu and openrsync), the probe failing, timing out and throwing, partial transfer, signal, mv, rm -rf, and robocopy with its inverted logging, then changeGameInstallPath's move --skip-move call, 18 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/move.oracle.test.ts (23 tests, compare mode; MANIFEST count 18 == floor 18; every rm -rf case carries the D-30 note)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The rsync, openrsync and robocopy progress output is written in the test and labelled synthetic; a real transfer was never captured, and nothing real is spawned"
    verification: []
    human_judgment: true
    rationale: "Whether openrsync's --progress lines have the shape the parser expects, and robocopy's real chunking, need a live move (a live step owed to 91-16 or Phase 99)"

duration: 18min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 09: golden/flows and golden/move Summary

**Every legendary command flow (install, update, repair, uninstall, import, syncSaves, forceUninstall, toggleGamesSync) recorded from the real TypeScript over the scripted runner (69 cases), and the move-install over scripted rsync, mv, rm and robocopy (18 cases), before any Rust for them exists**

## Performance

- **Duration:** about 18 min
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 108 changed in the plan (2 test sources, 3 edited helpers, 87 goldens and manifests, 7 and 2 seed trees)

## Accomplishments

- `flows.oracle.test.ts` drives the real `LegendaryGame` from a real `LegendaryLibraryManager` (`withLibraryRig`) over a seeded fake profile, one case per branch. Each golden records `calls` with their results, the `runnerCalls` in the shape the Rust replay also records (argv, env with `LEGENDARY_CONFIG_PATH` as `<CONFIG>`, abort id, `logMessagePrefix`, log writer targets such as `legendary/<app>/install`, `observes`), the shortcut channel asks (`rustInvocations`), `spawnCalls`, `processCalls`, store writes, `frontend` messages (`gameStatusUpdate`, `progressUpdate`, `refreshLibrary`, `pushGameToLibrary`), `bus` emits, the log lines, the library `state`, the bytes of `third-party-installed.json`, and an `input` block (settings, platform, the scripts that answered). Nothing is mocked and nothing is spawned.
- Install: plain, `--max-workers`/`--no-https` settings, an `sdlList`, an empty `sdlList`, the `info` run when the install info is not cached, the `MemoryError:` retry with `--max-shared-memory 5000` (two runs under the same abort id, the second with no `logMessagePrefix`), abort through the registry, a `signal` error that is returned and not logged, an error that is logged, a rejecting shortcut add that is only warned, a third-party app that is neither EA nor Ubisoft, the macOS post-steps (a 64-bit verdict, an inconclusive arch, no install path, a Mac title on a non-Mac host), and EA and Ubisoft on Windows (installer run, code 3 as abort, a failing installer, download failing) and macOS (no installer run), plus an EA add to an existing third-party file.
- Update (up to date, progress output, settings, error, signal, abort), repair (plain, settings, error, abort), uninstall (normal, error, abort, third-party, third-party not listed), import (success, the missing-folder `ERROR:` line, two `ERROR:` lines joined, a failing exit), syncSaves (no path, each of the five `arg` flags, an `arg` without a dash, naming the save-path option, a space inside it, a failing exit, a relative path), forceUninstall (normal, a failing run) and toggleGamesSync (unlink, valid and invalid prefix, runner error, stderr `ERROR` and `error`, the success text, and on Windows with the manifests folder present and absent, and unlink creating it).
- `deltas.json` carries `install-post-steps-run-in-ts`: the shortcut add and the macOS `refreshInstalled`, `getGameInfo(app, true)` and arch check act on TS-owned state, so the Rust install op of 91-14 does not run them in 91; its replay drops the `shortcuts_add` invocation, every `processCalls` entry, the `pushGameToLibrary` message and the post-step state and store writes. 91.1 removes the key.
- `move.oracle.test.ts` pins `moveInstall` over `moveOnUnix` (the `rsync --version` probe through a scripted `runner.run`, gnu and openrsync flavours with their argv and progress chunks, the probe failing, timing out and throwing into the `mv -f` fallback, a partial transfer, a signal, `mv` failing, the `rm -rf` of the old folder, a failing `rm`) and `moveOnWindows` (robocopy `/MOVE /MIR /NJH /NJS /NDL`, codes 0, 1 and 8, percent and filename chunks), then `changeGameInstallPath`'s `move --skip-move` call, with a case where it fails.
- Helpers: `libraryRig` gained `settings`, `rustChannels`, `spawn`, `processRunner` and `bus` (every addition only appears in a record when asked for, so the 91-08 goldens are unchanged), and `scriptedRunner` gained `createScriptedProcessRunner`, with harness tests.

## Task Commits

1. **Task 1: Tracer, one real install through the TS flow** - `6747a3ff0` (feat). Tracer gate: the verify command was re-run end to end and passed, so expansion followed.
2. **Task 2: golden/flows, 69 cases** - `0943208da` (feat)
3. **Task 3: golden/move, 18 cases** - `be44c927f` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## D-20 candidates

Kept as the TypeScript recorded them; the Rust plan that copies one files the todo (D-15). Case ids in brackets.

1. **The MemoryError retry is dead code on a non-zero exit.** The runner answers a failing run with `stderr` set to `Process exited with code N`, so `res.stderr.includes('MemoryError:')` is false for the committed (exit 1) transcript: one run, the error logged (`flows--install--memory-error-on-a-non-zero-exit-never-retries`). The retry only runs when legendary prints the traceback and exits 0 (`flows--install--memory-error-retries-with-max-shared-memory`, a synthetic exit-0 copy). The retry's second run has no `logMessagePrefix`.
2. **syncSaves injects its `arg` as a parameter.** `[arg]: true` is a command key: a flag is passed through whatever it is (`--save-path` takes the first position and is later overwritten with the path: `sync-saves <app> --save-path <path> -y`; `--skip-upload --skip-download` becomes one argv element), and an `arg` that does not start with `-` is silently dropped (`flows--syncsaves--an-arg-can-name-the-save-path-option`, `...-with-a-space-is-one-argument`, `...-without-a-dash-is-dropped`). A relative `path` throws the zod error text out of `syncSaves`; an empty one returns `No path provided.`. The result is the collected output whatever the exit (`...runner-error-still-returns-the-collected-output`).
3. **Robocopy's exit code is read inverted.** A non-zero code (1, a successful copy, and 8, a failure) logs `Finished Moving`; code 0 logs `Error: <stderr>` (an empty stderr: the line is `Error: `); every case returns `done` and then changes the install path (`move--windows--robocopy-code-0-logs-the-stderr-as-an-error-and-is-done`, `...-code-1-...`, `...-code-8-is-still-done`).
4. **`/MIR` purges the destination.** The robocopy argv `/MOVE /MIR` mirrors the source onto `<new>/<folder>`, deleting anything extra there (recorded in the spawn argv of every robocopy case).
5. **`moveInstall` logs its first line with the GOG prefix** (`Moving <title> to <path>` as `Gog`), and the rsync probe failure and the robocopy and rsync outcomes with `Gog` or `Backend`, never `Legendary`; only the final `Error moving ...` uses `Legendary`.
6. **moveOnUnix's rsync progress loses the bytes of the first line of a chunk**: the handler `trim()`s the chunk before it splits it, so `^\s+(\d+)` cannot match the first line and its `bytes` stay `"0"`; a later line in the same chunk keeps its indentation and reads (`24 MiB`) (`move--mac--gnu-rsync-moves-and-removes-the-old-folder`).
7. **A failing `rm -rf` after a good rsync is ignored**: the result is `done`, the install path changes and the old folder stays (`move--mac--rm-failing-after-a-good-rsync-is-ignored`). A failing `changeGameInstallPath` (`move --skip-move`) is only logged and the move is `done` (`...skip-move-failing-is-logged-and-the-move-is-done`, on both OS paths). A move signalled by a signal (`code` null) is an error with an empty message.
8. **EA and Ubisoft installs mark the game installed whatever the installer did.** On Windows any code but 3 (even 1) adds the game (`...installer-failing-still-adds-the-game`); on macOS and Linux no installer runs and the game is still added (`...-mac-runs-no-installer-and-adds-the-game`). Code 3 is an abort and adds nothing. A third-party app that is neither returns `{ status: 'error' }` with no error text.
9. **Uninstalling a third-party app not in `third-party-installed.json` drops the last entry** (`splice(-1, 1)`, `flows--uninstall--third-party-app-not-listed-drops-the-last-entry`, the same quirk 91-08 recorded for the library's remove).
10. **An abort ends `update()` as `done`** (only `res.error` is read; `gameStatusUpdate` `done` is sent, `flows--update--abort-ends-as-done`), `repair()` returns the `abort: true` result as is, and `uninstall()` on an abort or an error sends `refreshLibrary` anyway and keeps the install (`...abort-keeps-the-install`, `...runner-error-keeps-the-install`).
11. **`importGame` sets `error` to `''` on success** (`(res.error ?? '') + errorMatch`), joins every `ERROR:` line with no separator, and on a non-zero exit the `ERROR:` lines are lost because the runner has replaced stderr, so the error is only `Process exited with code N` (`flows--import--error-lines-are-joined-without-a-separator`, `...runner-error-exit`). A shortcut add runs after every import, success or not.
12. **`toggleGamesSync` creates the Windows manifests folder even to unlink**, tests stderr for the substrings `ERROR` and `error` (an exit-0 run printing either is the string `Error`), and returns `<stdout> - <stderr>` on success (`flows--togglegamessync--windows-unlink-still-creates-the-manifests-folder`, `...stderr-with-lowercase-error-is-an-error`).
13. **`forceUninstall` sends `refreshLibrary` after any resolved run**, including a failing exit, and only a thrown run is logged with no refresh (`flows--forceuninstall--a-failing-run-is-logged-and-sends-no-refresh`).
14. **A rejecting shortcut add after an install is only a warning**; the install is `done` (`flows--install--shortcuts-rejecting-is-only-warned`).

## Decisions made overnight

- The synthetic MemoryError copy has exit 0, labelled synthetic by its meta, because the plan's `install-memory-error` then `install-capture-title` script cannot reach the retry (candidate 1). The committed transcript is still recorded, with no retry.
- The failing installer download is intercepted on `axiosClient` by a request adapter that rejects, and the successful transfer (EasyDl, a third-party client) is not recorded; the installer-present branch stands in for it.
- The macOS post-step cases use a stand-in legendary that writes `installed.json` after the run (recorded as `legendaryWrites`) and a stand-in Mach-O file in the profile, with `lipo` scripted.
- `FLOWS_FLOOR` is 69 and `MOVE_FLOOR` 18, both constants in the tests; each MANIFEST floor equals its count (the plan asks for at least 35 and 14).
- The three-OS compare of the goldens is owed to CI (D-32b); a Windows host spells a profile path with backslashes, which the normaliser does not rewrite.

## Deviations from Plan

**1. [Rule 3 - Blocking] Shared rig and runner helpers outside the plan's file list**
- **Found during:** Task 1
- **Issue:** the flows need `config.getSettings()` values, the shortcut rust channels, a scripted `spawnAsync` and `runner.run`, and the bus emits; the 91-08 rig had none of them, and copying the rig would have diverged.
- **Fix:** `libraryRig.ts` options `settings`, `rustChannels`, `spawn`, `processRunner`, `bus` (each field appears in a record only when asked for, so the 91-08 goldens did not change), `createScriptedProcessRunner` in `scriptedRunner.ts`, and a harness test for it.
- **Files modified:** `libraryRig.ts`, `scriptedRunner.ts`, `harness.test.ts`
- **Committed in:** Task 1 (`6747a3ff0`) and Task 3 (`be44c927f`)

**2. [Rule 1 - Bug] The scripted spawnAsync turned a null exit code into 0**
- **Found during:** Task 3 (the signal case ran `rm -rf` and said `Finished Moving`)
- **Issue:** `code: step.result?.code ?? 0` in `createScriptedSpawnAsync` (91-06) read `null`, a child ended by a signal, as a clean exit, so a recorded signal case would have pinned the wrong behaviour.
- **Fix:** an explicit `undefined` test, and a harness test that a null code stays null. The 91-06 and 91-08 goldens are unchanged (no case used a null code).
- **Files modified:** `scriptedRunner.ts`, `harness.test.ts`
- **Committed in:** Task 3 (`be44c927f`)

**3. [Rule 1 - Plan misreading] The MemoryError retry needs an exit-0 transcript**
- **Found during:** Task 2
- **Issue:** the plan scripts `install-memory-error` then `install-capture-title`; the first is exit 1, and the runner replaces its stderr, so no retry would happen and the second step would never be used.
- **Fix:** a synthetic exit-0 copy of the traceback for the retry case, the committed transcript for a no-retry case (D-20 candidate 1).
- **Files modified:** `flows.oracle.test.ts`
- **Committed in:** Task 2 (`0943208da`)

**Total deviations:** 3 (1 blocking, 2 bugs or misreadings). **Impact:** none on scope; the files the plan lists are all present, plus the two helper files and one test.

## Issues Encountered

- `pnpm find-deadcode` still fails only on the findings 91-03 introduced (`meta/legendaryRedact.ts`, `meta/captureLegendaryTranscripts.ts`, already in `deferred-items.md`); nothing new from this plan.
- The `gsd-plan-head-before` ledger file could not be written (the sandbox refused a write under the shared git directory), so `plan_head_before` is the HEAD at the start of the plan (`47c2535e7`) and the commit count is `git rev-list --count 47c2535e7..HEAD` before this summary (3).
- No live step is owed by this plan. Nothing was pushed; the three-OS CI compare of the goldens is owed (D-32b).

## Known Stubs

None.

## Threat Flags

None. The tests spawn nothing and read only the disposable profile and committed fixtures; the argv are recorded as vectors (T-91-21: the `arg` quirk is candidate 2), the recorded env is only `LEGENDARY_CONFIG_PATH` normalised (T-91-22), and no package was installed (T-91-SC). The 91-03 leak scan walks `golden/flows` and `golden/move` with their seeds and passes.

## Next Phase Readiness

- 91-14, 91-15 and 91-16 replay golden/flows and golden/move: the argv, env, abort ids (`<app>` per run, `toggle-sync`), log writer targets, frontend messages, bus emits, store writes and file effects are recorded; the install replay drops what `install-post-steps-run-in-ts` lists.
- D-20 candidates 1 to 14 are the list a Rust plan files todos from; candidates 3 to 7 belong to 91-16.

## Self-Check: PASSED

- Files: `flows.oracle.test.ts`, `move.oracle.test.ts`, `golden/flows/MANIFEST.json`, `golden/flows/deltas.json`, `golden/move/MANIFEST.json` present.
- Commits `6747a3ff0`, `0943208da` and `be44c927f` are ancestors of HEAD.
- Acceptance: flows MANIFEST count 69 == floor 69 (>= 35); move MANIFEST count 18 == floor 18 (>= 14); `deltas.json` has `install-post-steps-run-in-ts` (1 match); the tracer case records one `install` run with the app name as abort id, `observes` true, `progressUpdate` messages and `{ status: 'done' }`; the MemoryError case records two install calls, the second with `--max-shared-memory 5000`; the import case records the joined `ERROR:` lines as the error with no separator; the robocopy code 0 case records the `Error:` log and `done`; the rsync success case records `rm -rf <old path>` after `Finished Moving`; `jest.mock(` count over the new and edited files is 0.
- Plan verification: both oracle tests, `legendaryFixtureRedaction.test.ts`, `fakeHomeIsolation.test.ts`, the harness test and the 91-06 to 91-08 oracles pass in compare mode (590 tests over `storeManagers/legendary` and the harness); `tsc --noEmit`, eslint and `prettier --check` are clean over the touched sources.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
