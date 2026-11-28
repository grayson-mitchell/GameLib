---
phase: 91-epic-legendary-runner
plan: 07
subsystem: testing
tags: [legendary, epic, oracle, golden, progress, install, update, fragmentation, classifiers]

requires:
  - phase: 91-04
    provides: the real install, update, repair, aborted and dry-run transcripts and the info-json-installed capture
  - phase: 91-06
    provides: the oracle harness (withLegendaryOracleProfile, writeOrCompareGolden, syncManifest, fragment, loadTranscript) and golden/classify
provides:
  - "src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts: the real LegendaryGame.onInstallOrUpdateOutput replayed chunk by chunk over a real LegendaryLibraryManager on a fake profile"
  - "golden/progress: 55 cases, MANIFEST { count: 55, floor: 55 }"
  - "golden/classify grown to 52 cases (the 91-04 dry-runs and the unknown-app install failure), MANIFEST { count: 52, floor: 52 }"
affects: [91-11, 91-14, 91-17]

actuals:
  tokens: 5400
  tasks: 2
  commits: 3
plan_head_before: 466abf93360823315225bf9b26a92892d10e3bd9
plan_head_after: 8eda073cba43c4cdef96fb0bc6a90e5eb40f7521

tech-stack:
  added: []
  patterns:
    - "progress golden is self-contained: every step carries the pipe and text handed to the parser plus the events it caused, so the Rust replay needs no fragmentation code of its own"
    - "non-finite numbers are recorded as their name (Infinity, NaN), an undefined field is absent"
    - "a platform rewrite is proven by running the macOS case again in the same test and comparing events, not by trusting two goldens"

key-files:
  created:
    - src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/progress/ (55 cases and MANIFEST.json)
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/classify/ (3 cases added)
  modified:
    - src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/classify/MANIFEST.json

key-decisions:
  - "Case ids follow 91-06's generator, so the new classify cases are classify--launch-launch-dry-run-installed and classify--launch-launch-dry-run-no-bottle (prefix plus the transcript name), and classify--launch-install-unknown-app; the plan's shorter spellings would have broken the one naming rule"
  - "launch-dry-run-no-bottle is added too although the plan names only two transcripts: 91-06 left both 91-04 dry-runs for this plan"
  - "repair-capture-title is replayed as 'installing' although TS repair() passes no onOutput, because the plan lists it and it pins what the parser does with the verification progress output"
  - "The golden records each piece's text, so the 'line' and 'split-mid-line' cases are self-contained; the slice is 716 KB"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/progress: the chunk-stateful progress parser recorded from the real TS over the real install, update, repair, aborted and memory-error transcripts at recorded, line, whole, split-mid-line, CRLF, Windows and Linux forms, plus carry-over and boundary cases, 55 cases"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/progress.oracle.test.ts (61 tests, compare mode; MANIFEST count 55 == floor 55; the matrix test enumerates every transcript at every variant)"
        status: pass
      - kind: unit
        ref: "progress.oracle.test.ts 'every windows and linux variant records the events of its macOS case (D-05)' (12 variants)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (the leak scan walks golden/progress)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/classify gains the three 91-04 transcripts, answers recorded as the TS gave them"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/storeManagers/legendary/__tests__/oracle/classify.oracle.test.ts (56 tests, compare mode; MANIFEST count 52 == floor 52)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Real Windows and Linux progress output is not captured: the windows and linux cases are the Mac captures with paths rewritten (and CRLF for Windows)"
    verification: []
    human_judgment: true
    rationale: "D-05 leaves real Windows and Linux output to Phase 99"

duration: 25min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 07: golden/progress and the grown golden/classify Summary

**The chunk-stateful install and update progress parser recorded from the real TypeScript over the real transcripts at four fragmentations, CRLF and Windows and Linux path rewrites (55 cases), and the 91-04 dry-run and failure transcripts added to golden/classify (52 cases)**

## Performance

- **Duration:** about 25 min
- **Tasks:** 2 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)
- **Files:** 62 changed in the plan (2 test sources, 58 goldens and manifests, plus the classify manifest)

## Accomplishments

- `progress.oracle.test.ts` builds a real `LegendaryLibraryManager` on `createTestManagerDeps` over a fresh fake-HOME profile seeded with the capture title's `metadata/<app>.json`, takes the real `LegendaryGame` from `getGame`, and feeds every piece to the real `onInstallOrUpdateOutput(action, chunk, manifest download_size)` with the title's `download_size` (145327437 bytes) read from the `info-json-installed` capture. Per piece it records the `progressUpdate` frontend message, the `progressUpdate-<app>` bus emit, the `Progress for` log line (a `backend/logger` spy, no module mock), `getCurrentDownloadSize()` and the progress the parser still holds afterwards (`tmpProgress`).
- Matrix: six transcripts (`install-capture-title`, `install-aborted`, `install-memory-error`, `repair-capture-title`, `update-capture-title`, `update-progress-synthetic`) at seven variants each (`recorded`, `line`, `whole`, `split-mid-line`, `recorded-crlf`, `windows`, `linux`) is 42 cases, enumerated by a test so a missing combination fails. `windows` rewrites the `<SCRATCH>` paths to `C:\Users\<user>\gamelib-scratch\...` with CRLF and `linux` to `/home/<user>/gamelib-scratch/...`; a test replays each against its macOS `recorded` case and asserts equal events (D-05).
- Four carry-over cases (two runs on one game instance) and nine boundary cases (inline chunks) bring the slice to 55.
- The recorded install case emits 8 progress updates, each with all five fields set; the same transcript emits 1 at `whole`, 8 at `line` and 0 at `split-mid-line`, which is the Pitfall 1 evidence that a line-oriented parser answers differently (the test asserts it).
- golden/classify: `launch-dry-run-installed`, `launch-dry-run-no-bottle` and `install-unknown-app` through `classifyLegendaryLaunchFailure` with the real `LEGENDARY_LAUNCH_OUTPUT_CAP` capture, in the shape 91-06 recorded.

## Task Commits

1. **Task 1: Tracer then matrix** - `dd4e5a316` (tracer: one case end to end, verify re-run in auto mode and passing, so expansion followed) and `1dbbace40` (the matrix, 55 cases)
2. **Task 2: golden/classify grows by the 91-04 transcripts** - `8eda073cb` (feat)

**Plan metadata:** the docs commit that carries this file, STATE.md and ROADMAP.md.

## A1 findings

What the TS launch-failure classifier answered over the three new captures:

| Capture (source) | `classifyLegendaryLaunchFailure` | Matches the TS tests' assumption |
| --- | --- | --- |
| `launch-dry-run-installed` (real, exit 0) | `null` | yes: an installed-title dry run prints no login marker |
| `launch-dry-run-no-bottle` (real, exit 1, CrossOver default bottle missing) | `null` | yes: a bottle failure is not a credentials failure |
| `install-unknown-app` (real, exit 1, `Could not find "..." in list of available games`) | `null` | yes: an unknown app is not a sign-in failure |

No new A1 finding: none of the three prints `Stored credentials are no longer valid` or `Login failed, cannot continue`, so none classifies as a login failure.

## D-20 candidates

Kept as the TS recorded them; the Rust plan that copies one files the todo (D-15).

1. **`tmpProgress` persists across runs on one game instance.** Stopping a run after the ETA chunk leaves `eta` set; the next run's first emit carries it (`progress--carry-over--eta-persists`: 0 emits in run 1, 8 in run 2, the first with the old ETA).
2. **`currentDownloadSize` is kept across runs.** A run that never prints `Download size:` computes its percent from the previous run's value (`progress--carry-over--download-size-kept`).
3. **Percent comes from `totalDownloadSize` in bytes rounded to MiB with two decimals**, the cache share being `total - currentDownloadSize`; it is not clamped (`progress--boundary--percent-over-100`: 144.3, and a missing `Download size:` line puts the cache share at the whole total, `...--no-download-size-line`).
4. **`percent` is undefined when negative** (`progress--boundary--negative-percent`: `Download size` above the total, nothing is ever sent).
5. **An emit needs all five fields non-empty.** A zero total with a positive downloaded value sends `percent: Infinity` (`...--zero-total`, recorded as the string `"Infinity"`); 0 over 0 and an undefined total (`install()` passes `info.manifest?.download_size`) give NaN, so percent is undefined and nothing is sent (`...--zero-total-zero-downloaded`, `...--undefined-total`).
6. **A speed of 0 is treated as unfilled on the next chunk.** `!progress.downSpeed` re-parses, and a following chunk with no `Download` line overwrites it with undefined, so `Download 0.00` in one chunk and `Disk` in the next never emits (`progress--boundary--zero-speeds`); in one chunk a 0 speed is sent.
7. **The first ETA wins until the next emit** (`progress--boundary--eta-first-wins`); with two reports in one chunk only one update is sent and the first match of each field is used (`...--two-reports-one-chunk`).
8. **Nothing is buffered across chunks, so a mid-line split loses the value.** Every `split-mid-line` case emits 0 updates, for both real transcripts that otherwise emit 8. A Rust parser that buffers partial lines must either keep this or file the delta.
9. **TS `repair()` passes no `onOutput`**, so the repair transcript never reaches the parser in the TS; `repair-capture-title` is replayed only to pin what the parser does with its output (0 emits at every variant).

## Decisions made overnight

- Case-id spelling for the classify additions follows the existing generator (see key-decisions).
- The golden stores each piece's text and the events it caused, not a recipe over the transcript, so the Rust replay can compare chunk by chunk without implementing `fragment`.
- `PROGRESS_FLOOR` is 55 and `PATH_VARIANT_CASES` 12, both constants in the test; the MANIFEST floor equals the count (the plan asks for at least 30).

## Deviations from Plan

None - plan executed exactly as written. (The tracer's own `<verify>` carries the count of 30; the tracer commit held one case, as the plan's action describes, and the matrix commit met the full verify.)

## Issues Encountered

- `pnpm find-deadcode` was not re-run: the plan adds only test sources and fixtures, and the existing failures from 91-03 are already logged in `deferred-items.md`.
- No live step is owed by this plan. Nothing was pushed; the three-OS CI compare of the goldens is owed (D-32b).

## Known Stubs

None.

## Threat Flags

None. The test spawns nothing, reads only the disposable profile and the committed fixtures, and the goldens carry placeholders only (`<SCRATCH>`, `<user>`); the 91-03 leak scan walks `golden/` and passes.

## Next Phase Readiness

- 91-11 replays golden/progress from Rust; 91-14 and 91-17 reuse the Rust parser for install, update and the EOS install (the EOS call site, `eos_overlay.ts:154`, uses the same method with `installing`).
- The flow oracles of 91-08 and later can build on `withLegendaryOracleProfile`, `createScriptedRunner` and the abort registry as before.

## Self-Check: PASSED

- Files: `progress.oracle.test.ts`, `golden/progress/MANIFEST.json`, the three new classify goldens and the edited `classify.oracle.test.ts` are present.
- Commits `dd4e5a316`, `1dbbace40`, `8eda073cb` are ancestors of HEAD.
- Acceptance: progress MANIFEST count 55 == floor 55 (>= 30); classify MANIFEST count 52 == floor 52 (>= 17); the recorded install case emits at least one update with all five fields; the matrix test enumerates every transcript at all seven variants; `jest.mock(` count over the new test is 0.
- Plan verification: both oracle tests pass in compare mode; `legendaryFixtureRedaction.test.ts` and `fakeHomeIsolation.test.ts` pass; `tsc --noEmit`, eslint and `prettier --check` are clean over the touched sources.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-29*
