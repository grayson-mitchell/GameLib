---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 06
subsystem: testing
tags: [jest, oracle, golden, gogdl, runner-adapter, axios, fake-home]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-03 (the gamelib-gog crate and its tests/fixtures tree); 92-05 Task 1 (.prettierignore entry for the fixtures tree, the gogFixtureRedaction walk)"
provides:
  - "gogOracle/harness.ts: withGogOracleProfile (fresh fake HOME, TZ=UTC, Date pinned at PINNED_NOW_MS, injected platform), the golden/manifest/delta/transcript/fragment helpers, the scripted login window"
  - "gogOracle/scriptedRunner.ts: a scripted requestRustInvoke under the REAL createRunnerAdapter, RecordedRunnerCall, RunnerScriptStep"
  - "gogOracle/scriptedHttp.ts: one axios dispatcher on axios and axiosClient, Replay-shaped exchanges, loadRecordedExchanges"
  - "golden/runner: 33 cases over every gogdl subcommand but launch on darwin, linux and win32, floor 33"
affects: [92-08, 92-09, 92-10, 92-11, 92-12, 92-13, 92-14, 92.1]

actuals:
  tokens: 43450   # chars/4 over the three task commits' diff (173837 chars; 33 goldens are most of it)
  tasks: 3
  # MEASURED, not narrated. `git rev-list --count plan_head_before..HEAD` reads 4 because the concurrent
  # phase-91 session committed c605838f4f in between; the three 92-06 commits are 953114567b, b151aaee84, c3a39cc846.
  commits: 3
plan_head_before: e0bdee5e3f404b3a2f9410908008706d536d7d3c
plan_head_after: c3a39cc846ab81b8a95a8c5b3a6b5e345546b3c4

tech-stack:
  added: []
  patterns:
    - "Oracle at the requestRustInvoke seam: the real adapter and the real runRunnerCommand run, so the recorded request is what Rust's call_runner receives"
    - "A recording stream table (createRecordingRunnerStreams) wraps the real createRunnerStreams so `delivered` is what the caller's onOutput received, not what the transport sent"
    - "One stable axios adapter installed with jest.replaceProperty on both axios.defaults and axiosClient.defaults, restored in the harness finally"

key-files:
  created:
    - src/backend/testUtils/gogOracle/harness.ts
    - src/backend/testUtils/gogOracle/scriptedRunner.ts
    - src/backend/testUtils/gogOracle/scriptedHttp.ts
    - src/backend/testUtils/gogOracle/__tests__/harness.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/runner.oracle.test.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/runner/ (33 cases and MANIFEST.json)
  modified:
    - src/backend/testUtils/steamServicesOracle/harness.ts

key-decisions:
  - "withUtc and pinDate are exported from steamServicesOracle/harness.ts and reused, as the plan says (two `export` keywords, no other change)"
  - "injectPlatform from launchOracle/probes.ts is reused for process.platform and the environment flags, rather than a second copy"
  - "The golden shape is { family, case, platform, entry, input: { args, seed }, reply, runnerCalls, delivered, result: { returned | threw, execResults }, rust }; reply, delivered and result.execResults are aligned with runnerCalls"
  - "ExecResult.fullCommand is the literal <REDACTED_BY_RUST>: Rust builds the redacted line, gamelib-launch golden/runner pins it"
  - "Only download records the credentials auth call; repair, update and save-sync seed the credential cache (input.seed.credentials = cached) so each golden holds the one subcommand it is named for"

patterns-established:
  - "Case ids are <command>--<platform>[--<variant>]; each command runs on all three platforms, and a self-test enforces it"
  - "A secret appears in a golden only as <TOKEN>, the user id only as <USER_ID>, profile paths only as <HOME>/<CONFIG>/<TOOLS>/<BIN>/<REPO>; process.arch after <BIN>/ is <ARCH>"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan builds the harness and one golden family and does not close it

duration: 95min
completed: 2026-12-12
---

# Phase 92 Plan 06: the GOG TS oracle harness and golden/runner Summary

**The GOG oracle harness runs the real `runRunnerCommand` and the real `createRunnerAdapter` over a scripted `requestRustInvoke`, and records the exact `launch_runner_call` request, the settled `ExecResult` and the delivered chunks for 33 cases: every gogdl subcommand except launch, on darwin, linux and win32.**

## Performance

- **Duration:** ~95 min
- **Tasks:** 3 (Task 1 tracer, Task 2 self-tests, Task 3 the golden family)
- **Files:** 5 created under `src/`, 1 modified, 34 fixture files

## Accomplishments

- **Tracer (Task 1).** `info--darwin` is recorded through `getInstallInfo` -> `runRunnerCommand` -> `createRunnerAdapter`. A second write run is byte-identical; `gogFixtureRedaction` passes over it.
- **Seams (Task 2).** The HTTP and login-window seams are scripted and recorded, and every guard has a self-test that proves it can fail (23 tests in `harness.test.ts`): a hand edit of one byte, a missing golden (the message names `GAMELIB_WRITE_GOG_GOLDEN=1`), an empty case list, a lowered floor, an extra file, an unscripted runner/Rust/HTTP/login-window call (the message names only the subcommand, channel, method + host + path, or seam method), TZ/Date/platform restored with the profile directory gone, and `fragment` keeping each pipe's text in every mode.
- **golden/runner (Task 3).** 33 cases, `MANIFEST.json` `{ count: 33, floor: 33 }`, `RUNNER_FLOOR = 33` carried in the test so editing the JSON cannot lower it. A second write run is byte-identical. No golden holds a path, an email, a home directory or a token other than `<TOKEN>` (the 92-05 leak gate runs over them).

### Case ids (33)

Each of the first ten commands has a `--darwin`, a `--linux` and a `--win32` case (30):

`version`, `auth-refresh`, `auth-code`, `info`, `import`, `redist`, `download`, `repair`, `update`, `save-sync`

Plus three variants: `info--darwin--branch-build`, `info--darwin--private-branch-password`, `alt-bin--darwin`.

`launch` is not here: it is recorded in 92-10's `golden/launch`, because its pre-call path is the launch funnel. `ls golden/runner | grep -c '^launch'` is 0.

### The log-line correction (for 92-14)

The "redacted log line" of 88 D-14 is Rust's since 88.2-22: `call_runner.rs` (about lines 1073-1083) builds and redacts it, and gamelib-launch `golden/runner` pins it. `golden/runner` of this plan therefore pins the line's INPUTS, not the line: the argv (`commandParts`), the env pairs, `logMessagePrefix` and the `logSanitizer` name (`gogAuth` on both auth commands, in 6 of the 6 `auth-*` goldens). 92-14 asserts the seam passes them on.

## Task Commits

1. **Task 1: Harness core, scripted runner and the gogdl info case (tracer)** - `953114567b`
2. **Task 2: Scripted HTTP, scripted login window and the harness self-tests** - `b151aaee84`
3. **Task 3: golden/runner for every gogdl subcommand and host platform, with the floor** - `c3a39cc846`

(`ROADMAP.md` tick and this SUMMARY are in the closing docs commit.)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The first Task 2 commit swept in another session's staged deletions**
- **Found during:** Task 2 commit
- **Issue:** A bare `git commit` committed the whole index, which held three staged deletions (`src/frontend/components/UI/HumbleExpiryToast/...`) belonging to the concurrent phase-91 session. The commit was `9eda8a98cf`, never pushed.
- **Fix:** `git reset --soft HEAD~1` (nothing else touched), then re-committed with an explicit pathspec (`git commit -- <my four files>`), which left the other session's deletions staged exactly as they were. Every later commit used the pathspec form. The surviving commit is `b151aaee84`; the other session later committed its own deletions in `c605838f4f`.
- **Files modified:** none beyond the plan's own
- **Verification:** `git show --stat` of `b151aaee84` lists only the four gogOracle files.

**2. [Rule 3 - Blocking] `withUtc` and `pinDate` were not exported**
- **Found during:** Task 1
- **Issue:** The plan says the harness uses steamsvc `withUtc` and `pinDate`; both were module-private in `steamServicesOracle/harness.ts`.
- **Fix:** added `export` to both (the file is not in the plan's `files_modified`, but the plan names the functions; copying 40 lines would have forked the TZ and Date pinning that the Steam oracles rely on).
- **Files modified:** `src/backend/testUtils/steamServicesOracle/harness.ts` (2 lines)
- **Commit:** `953114567b`

**3. [Rule 2 - Missing critical] `harness.ts` installs the HTTP seam on every case, not only when a case asks**
- **Issue:** The plan lists "any unscripted ... HTTP ... call rejects" as a guarantee. A seam installed only on request would let an unscripted GOG request reach the real network.
- **Fix:** `runCase` always calls `installScriptedHttp([])` and restores both adapters in a `finally`; `profile.scriptHttp(steps)` adds answers.
- **Commit:** `b151aaee84`

**4. [Rule 1 - Bug in my own first draft] knip and eslint findings**
- Un-exported six types and one function that only their own file used; tagged `PINNED_NOW_MS`, `LoginWindowCall`, `LoginWindowScript`, `recordDelta`, `loadTranscript`, `listTranscriptIds`, `loadRecordedExchanges`, `RecordedRunnerCall` and `RecordedReply` `@public` naming the plan that consumes each; replaced a `String(unknown)` in `scriptedHttp.ts`. `pnpm find-deadcode` reports no new finding.

## Authentication Gates

None.

## Known Stubs

None. Every reply in `golden/runner` is a labelled synthetic one by design (D-05), recorded as `"source": "synthetic"` in the golden's `reply`, and none stands in for missing wiring.

## Observations for later plans

- `axiosClient` carries its own default `User-Agent` (`GameLib/<version> (...)`), and a recorded exchange keeps it (it is a `PINNED_HEADERS` member). A family golden that records `axiosClient` requests will therefore move when the app version moves; 92-09 should decide whether to normalise it.
- `GOGGame.update`'s error path and `updateRedist`'s `onOutput` ran without extra scripting (`sendGameStatusUpdate` and `getGame('gog-redist')` both work over `createTestManagerDeps`), so 92-10 and 92-11 can script past the first call without new harness work.
- `meta/backendDiCeilings.cjs` currently prints `FAIL: new violation: .../steam/bridge/__tests__/bridgeSessionEnd.test.ts has 3 (jestMock) and no baseline entry`. That file is not this plan's and the jestMock count of gogOracle is 0; left alone.

## Threat Flags

None. No new network endpoint, auth path or schema; the harness reaches neither the real HOME nor the network (an unscripted call rejects).

## Owed forward

92.1: records the `facade` golden from the TS before deleting it, then deletes `gogOracle/` with the TS and keeps every golden.

## Self-Check: PASSED

- Files: `harness.ts`, `scriptedRunner.ts`, `scriptedHttp.ts`, `__tests__/harness.test.ts`, `runner.oracle.test.ts` and `golden/runner/MANIFEST.json` exist; `ls golden/runner | grep -c -- '--'` is 33; `MANIFEST.json` is `{ count: 33, floor: 33 }`.
- Commits: `953114567b`, `b151aaee84` and `c3a39cc846` are ancestors of HEAD.
- Gates, last run: `runner.oracle.test.ts` + `harness.test.ts` + `gogFixtureRedaction.test.ts` 80 passed; a second `GAMELIB_WRITE_GOG_GOLDEN=1` run left `golden/runner` byte-identical; `pnpm codecheck` exit 0; `pnpm find-deadcode` no new finding; `eslint` on the two directories clean; `prettier --check` on the five written source files clean (the goldens are prettier-ignored by 92-05).
- Not touched: `.prettierignore`, `package.json`, `knip.jsonc`, any Rust file, 92-05's transcripts and floors.
