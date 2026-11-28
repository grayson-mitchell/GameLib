---
phase: 91-epic-legendary-runner
plan: 06
subsystem: testing
tags: [legendary, epic, oracle, golden, argv, classifiers, scripted-runner, fake-home, transcripts]

requires:
  - phase: 91-03
    provides: the redacted real transcripts (status, list, dry-run, failure cases) and the leak scan that now also walks golden/
provides:
  - "src/backend/testUtils/legendaryOracle/harness.ts: withLegendaryOracleProfile, writeOrCompareGolden, syncManifest, assertManifest, expectEmptyCasesToFail, recordDelta, normalisePaths, loadTranscript, listTranscriptIds, fragment"
  - "src/backend/testUtils/legendaryOracle/scriptedRunner.ts: createScriptedRunner (records the normalised call shape, answers from a transcript, recording abort registry), createScriptedSpawnAsync, createScriptedRustInvoke"
  - "golden/argv: 93 cases pinning LegendaryLibraryManager.commandToArgsArray, MANIFEST { count: 93, floor: 93 }"
  - "golden/classify: 49 cases pinning classifyLegendaryStatus and classifyLegendaryLaunchFailure over the real transcripts, MANIFEST { count: 49, floor: 49 }"
affects: [91-07, 91-08, 91-09, 91-10, 91-11, 91-12, 91-13, 91-14, 91-15, 91-16, 91-17]

actuals:
  tokens: 32800
  tasks: 3
  commits: 3
plan_head_before: 5d055dd4d7088b011b8ec391e4f3aecc5ce833e3
plan_head_after: 97c59aeb3fb1cb73fd53f32de7e34fcbdac4c3bd

tech-stack:
  added: []
  patterns:
    - "TS-only golden recorder: GAMELIB_WRITE_LEGENDARY_GOLDEN=1 writes, the default compares, a hand edit fails; MANIFEST floor ratchets and the test carries the floor as a constant"
    - "scripted runner over the real transcripts: fragmentation modes, CRLF, a recording abort registry that ends the in-flight run for an abort id, no jest.mock"
    - "classify goldens name the transcript and record the answer, not the text; long fillers are recipes"

key-files:
  created:
    - src/backend/testUtils/legendaryOracle/harness.ts
    - src/backend/testUtils/legendaryOracle/scriptedRunner.ts
    - src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/argv.oracle.test.ts
    - src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/argv/ (93 cases and MANIFEST.json)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/classify/ (49 cases and MANIFEST.json)
    - .planning/phases/91-epic-legendary-runner/deferred-items.md
  modified: []

key-decisions:
  - "The golden mode, root and manifest options travel as one trailing LegendaryGoldenOptions object (mode, root), so the harness test can point a slice at a scratch directory and prove a hand edit fails without touching the committed goldens"
  - "classify goldens for a transcript record the transcript name, its real/synthetic label, the captured character count and the answer, never the text: the Rust test reads the same committed transcript"
  - "Per-title cases for launchFailure.test.ts use slug(title) as the case id (what assertCasesCoverTitles requires), the four source-text gates are excluded as dropped per D-15"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "The legendary oracle harness and scripted runner: golden write/compare, manifest floor guard, transcript loader, fragmentation, fresh fake-HOME profile, recorded call shape, abort registry, scripted spawnAsync and rustInvoke"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/testUtils/legendaryOracle/__tests__/harness.test.ts (27 tests: hand edit fails compare, unscripted call rejects naming its argv, fragment modes keep each pipe's text, CRLF, normalisePaths leaves no profile path, abort mid-delivery)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/argv: commandToArgsArray recorded from the TS over every command literal site and the builder semantics, 93 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/argv.oracle.test.ts (95 tests, compare mode; MANIFEST count 93 == floor 93)"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/classify: the status and launch-failure classifiers over the real 91-03 transcripts, each marker, the cap boundary and CRLF, 49 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts (53 tests, compare mode; assertCasesCoverTitles over launchFailure.test.ts)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (17 tests, the leak scan now walks golden/)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The Epic network-failure and the launch login-failed classes have no real transcript: list-network-down is synthetic and nothing real prints 'Login failed, cannot continue' from a launch"
    verification: []
    human_judgment: true
    rationale: "Needs the network off for one command and a real launch with dead credentials; owed under D-32a (91-HUMAN-UAT item 5)"

duration: 25min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 06: The legendary oracle harness, golden/argv and golden/classify Summary

**A TS-only golden harness and a transcript-driven scripted runner, with the argv builder (93 cases) and the sign-in and launch-failure classifiers (49 cases over the real captures) recorded from the TypeScript before any Rust for them exists**

## Performance

- **Duration:** about 25 min
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 149 changed in the plan (5 test and util sources, 2 manifests, 142 goldens)

## Accomplishments

- `legendaryOracle/harness.ts` carries the Humble contract for legendary: the mode comes from `GAMELIB_WRITE_LEGENDARY_GOLDEN`, goldens live under `src-tauri/crates/gamelib-legendary/tests/fixtures/golden/<slice>/`, `syncManifest` ratchets the floor and removes stale goldens, `assertManifest` enforces count == cases == files on disk with the floor carried by the test, `expectEmptyCasesToFail` proves the vacuous-pass guard, `recordDelta` is the only hand-driven writer. `withLegendaryOracleProfile` gives every case a fresh `createFakeHomeProfile()` with the macOS layout on every host, the derived legendary config dir seeded from a map or a fixture directory, and `normalise` / `normaliseValue` replacing the profile, config, tools, checkout and bundled-bin paths with `<HOME>`, `<CONFIG>`, `<TOOLS>`, `<REPO>`, `<BIN>` (both spellings of a macOS temp path). `fragment` re-cuts a transcript as `recorded`, `line`, `whole` or `split-mid-line`, with optional CRLF; `loadTranscript` reads a committed case and names a missing one.
- `legendaryOracle/scriptedRunner.ts`: `createScriptedRunner(script)` records each call as `{ commandParts, runner { name, logPrefix, bin: '<RUNNER_BIN>', dir: '<RUNNER_DIR>' }, env (sorted, normalised), abortId, logMessagePrefix, logWriters (targets), observes }` plus `wrappers`, `spawnClass`, `skipErrorHandler`, `trackKey`, `cwd`, `logSanitizer` when set, answers from a named transcript at the chosen fragmentation, builds the `ExecResult` the way the Rust runner does (each stream trimmed once; `Process exited with code N` as both error and stderr), and carries a recording abort registry: `aborts.call(id)` during delivery stops the delivery and answers `{ abort: true }` for the run holding that id. An unscripted call rejects naming its argv. `createScriptedSpawnAsync` and `createScriptedRustInvoke` do the same for `deps.spawnAsync` and `deps.requestRustInvoke`. No `jest.mock` anywhere (the count over these files is 0 and `backend-di-ceilings` still reads jestMock=1555).
- golden/argv: 93 cases, one per `LegendaryCommand` literal site in `games.ts`, `library.ts`, `user.ts`, `eos_overlay.ts`, `utils.ts`, `save_sync.ts`, `signInProbe/runnerProbes.ts` and `helperBinaries`, in the insertion order the site builds, plus the builder semantics (false, undefined, empty and zero skipped, numbers stringified, base flags before and after the subcommand key, `--install-tag=` then repeated `--install-tag`, the `--max-shared-memory 5000` retry, the launch `extraArguments` through npm shlex (13 shapes) and `gameArguments` after `--`).
- golden/classify: 49 cases. Every 91-03 status and list transcript through `classifyLegendaryStatus`, every dry-run and failure transcript through `classifyLegendaryLaunchFailure` with the real `LEGENDARY_LAUNCH_OUTPUT_CAP` capture, the rows of `classify.test.ts`, each marker alone, the cap boundary (ends at the cap: found; one character past: not found), CRLF variants, and one case per `launchFailure.test.ts` title (`assertCasesCoverTitles`; the four source-text gates are excluded as dropped per D-15).

## Task Commits

1. **Task 1: Tracer, the harness, the scripted runner and one argv case** - `f28aaadc6` (feat). Tracer gate: the verify command was re-run end to end in auto mode and passed, so expansion followed.
2. **Task 2: The full argv golden, 93 cases** - `5942d2883` (feat)
3. **Task 3: golden/classify, 49 cases** - `97c59aeb3` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## A1 findings

What the TS classifiers answered over each 91-03 capture, and whether it matches what `classify.test.ts` and `launchFailure.test.ts` assume:

| Capture (source) | `classifyLegendaryStatus` | `classifyLegendaryLaunchFailure` | Matches the TS tests' assumption |
| --- | --- | --- | --- |
| `status-json` (real, exit 0) | `healthy` | `null` | yes |
| `status-offline-json` (real, exit 0) | `healthy` | n/a | yes |
| `status-json-expired-token` (real, exit 1) | `expired` | `credentials` | yes: the expired-token capture classifies as expired |
| `list-third-party-expired-token` (real, exit 1) | `expired` | `credentials` | yes |
| `list-third-party` (real, exit 0) | `unknown` (no account JSON) | n/a | yes, by design |
| `list-empty-config` (real, exit 1, Python traceback) | `unknown` | `null` | yes |
| `list-network-down` (synthetic, exit 1) | `unknown` | `network` | yes, but only for a synthetic line |
| `launch-dry-run-not-installed` (real, exit 1) | n/a | `null` | yes: it prints no login marker |

- A1 holds for `Stored credentials are no longer valid`: both real expired-token runs contain it and classify as expired and as `credentials`.
- `HTTP request for login failed` is still only in the synthetic `list-network-down`; no real run has shown it (owed live, 91-HUMAN-UAT item 5).
- `Login failed, cannot continue` is in the real `list-third-party-expired-token` run only after the credentials marker, so the `login` class (the generic marker alone) has no real capture; a real `legendary launch` with dead credentials is still unobserved. The golden `...returns-login-when-only-the-generic-marker-is-present` records the class over the TS test's own string.
- The probe's `errored` and the launch's `errored` here are derived from the transcript exit (non-zero code or a signal), which is what `Boolean(res.error)` is for the Rust runner (`Process exited with code N`).

## D-20 candidates

Kept as the TS recorded them; the Rust plan that copies one files the todo (D-15).

1. **`download` subcommand has no positional.** `InstallCommand` allows `subcommand: 'download'`, but the builder's `switch` lists `install`, `update`, `info`, `sync-saves`, `uninstall`, `repair`, `move`, `eos-overlay`, `import`, `launch`, so no app name is pushed (`argv--download-has-no-positional` = `['download', '-y']`). No TS call site uses `download`.
2. **An unterminated quote in launch `extraArguments` throws** `Error: Got EOF while in a quoted string` out of `commandToArgsArray` (`argv--launch-extra-unterminated-double-quote`, `...single-quote`), after the user has confirmed the launch. The Rust `shlex` split returns no result for the same input, so the port has to choose between the throw and a dialog.
3. **npm shlex does not treat `#` as a comment**: `-a #-b -c` becomes `['-a', '#-b', '-c']` (`argv--launch-extra-hash-comment`). Check the Rust `shlex` crate's `#` handling against this golden before copying.
4. **`sdlList: []` emits a bare `--install-tag=`** (an empty array is truthy; `argv--install-empty-sdl-list`). Unreachable from `install()`, which guards with `sdlList?.length`.
5. **Falsy values are silently dropped**: `''` and `0` (e.g. `--max-workers 0`) never reach the argv (`argv--semantics-empty-string-and-zero-skipped`). Unreachable today (`PositiveInteger` and `NonEmptyString`).

## Decisions made overnight

- The case ids for the `launchFailure.test.ts` titles are `slug(title)`, as `assertCasesCoverTitles` requires; they do not carry the `classify--` prefix.
- The manifest floors are the case counts: argv 93 (the plan asks for at least 45), classify 49 (at least 15). Each test carries its floor as a constant.
- `fragment` mode `whole` is one piece per pipe (in first-appearance order), not one piece for both pipes, so each pipe's text stays intact.
- The status `healthy` sample uses `"account": "<DISPLAY_NAME>"` where `classify.test.ts` uses a made-up name, because a name value trips the 91-03 leak scan (the classifier answer is identical).
- The 91-04 dry-run transcripts (`launch-dry-run-installed`, `launch-dry-run-no-bottle`) are left for 91-07, as the plan says; this slice reads only the 91-03 cases.
- The scripted runner answers a signal exit as `Process terminated with signal S` for both `error` and `stderr` (the Rust runner test pins only the `error`); it has no `hold` support, since no committed transcript sets `hold`.
- Paths in goldens are placeholders; a Windows host spells a profile path with backslashes, which the normaliser does not rewrite. The three-OS compare is owed to CI (D-32b, nothing is pushed).

## Deviations from Plan

**1. [Rule 3 - Blocking] Knip flagged five exported harness types**
- **Found during:** Task 3 (`pnpm find-deadcode`)
- **Issue:** `LegendaryGoldenMode`, `TranscriptChunk`, `RecordedRunnerCall`, `RecordedSpawnCall` and `RecordingAbortRegistry` are consumed only by later plans.
- **Fix:** tagged each `@public` with the consumer named, as the Humble harness does.
- **Files modified:** `harness.ts`, `scriptedRunner.ts`
- **Verification:** `pnpm find-deadcode` reports no finding under `legendaryOracle/`
- **Committed in:** `97c59aeb3`

**2. [Rule 1 - Bug] A test sample tripped the redaction scan**
- **Found during:** Task 3 (`legendaryFixtureRedaction.test.ts` went red on three goldens)
- **Issue:** the `healthy` row of `classify.test.ts` uses `"account": "SomeName"`, which the leak rule reads as a display name.
- **Fix:** the sample carries `<DISPLAY_NAME>` (see decisions); the classifier answer is unchanged.
- **Files modified:** `classify.oracle.test.ts`
- **Committed in:** `97c59aeb3`

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug). **Impact:** none on scope.

## Issues Encountered

- `pnpm find-deadcode` still fails on findings that 91-03 introduced (`meta/legendaryRedact.ts`: `joinPipe`, `redactText`, `PlaceholderName`, `ReplaceCounts`; `meta/captureLegendaryTranscripts.ts` as an unused file). They are outside this plan's files and are logged in `deferred-items.md`.
- No live step is owed by this plan. Nothing was pushed; the three-OS CI compare of the goldens is owed.

## Known Stubs

None.

## Threat Flags

None. The harness spawns nothing, reads only the disposable profile and the committed fixtures, and the goldens carry placeholders (the 91-03 leak scan walks `golden/` and passes).

## Next Phase Readiness

- 91-07 can add the 91-04 dry-run transcripts to golden/classify and build its flow oracles on `withLegendaryOracleProfile`, `createScriptedRunner` and the abort registry (the EOS probes abort from their observer).
- 91-11 onward replays golden/argv and golden/classify from Rust; the call shape `scriptedRunner.ts` records is the one the Rust replay must record.

## Self-Check: PASSED

- Files: `harness.ts`, `scriptedRunner.ts`, `harness.test.ts`, `argv.oracle.test.ts`, `classify.oracle.test.ts`, `golden/argv/MANIFEST.json`, `golden/classify/MANIFEST.json` all present.
- Commits `f28aaadc6`, `5942d2883`, `97c59aeb3` are ancestors of HEAD.
- Acceptance: argv MANIFEST count 93 == floor 93 (>= 45); classify MANIFEST count 49 == floor 49 (>= 15); `jest.mock(` count over the new files 0; every `launchFailure.test.ts` title has a case or a reasoned exclusion; this file has "A1 findings" and "D-20 candidates".
- Plan verification: harness, argv and classify tests pass in compare mode; `legendaryFixtureRedaction.test.ts` and `fakeHomeIsolation.test.ts` pass; `tsc --noEmit`, eslint and prettier are clean over the new files.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
