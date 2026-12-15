---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 11
subsystem: testing
tags: [jest, oracle, golden, gogdl, progress-parser, resume-baseline, powershell-elevation, install, setup, redist, d-13]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-06 (the gogOracle harness: withGogOracleProfile, fragment, scripted runner and HTTP, golden and manifest helpers); 92-07 (the lifecycle transcripts, layouts/uninstall-capture-title.json, recorded/real/builds-capture-title)"
provides:
  - "parsers.oracle.test.ts: the golden/parsers recorder (PARSERS_FLOOR 105)"
  - "elevation.oracle.test.ts: the golden/elevation vector recorder (11 function files, ELEVATION_VECTOR_FLOOR 349)"
  - "install.oracle.test.ts and gogOracle/installRig.ts: the golden/install recorder and its rig (INSTALL_FLOOR 72)"
  - "golden/parsers: 105 cases, MANIFEST { count 105, floor 105 }, deltas.json {}"
  - "golden/elevation: 11 files, 349 vectors, MANIFEST { count 11, floor 11, vectors 349, vectorFloor 349 }, deltas.json {}"
  - "golden/install: 72 cases, MANIFEST { count 72, floor 72 }, deltas.json {}"
affects: [92-13, 92-16, 92-21, 92-23, 92.1]

actuals:
  tokens: 394300   # chars/4 over the added lines of the three task commits (1577385 chars; the 189 goldens are most of it)
  tasks: 3
  # MEASURED: `git rev-list --count plan_head_before..HEAD` reads 3, and all three are 92-11 commits.
  commits: 3
plan_head_before: 921227ce13c103560166024a7df651e8b7474817
plan_head_after: 377494ee73a72b51b0896edc251a00600584a3f6

tech-stack:
  added: []
  patterns:
    - "The family helper is a file of its own (gogOracle/installRig.ts); harness.ts, .prettierignore, package.json and knip.jsonc are untouched, so there is no harness export to report"
    - "A string of thousands of characters is a recipe in a golden's input ({ repeat, count }) and a { length, utf8Bytes, sha256 } in its output, so a 30 000-character statement is a digest, not a 30 KB line"
    - "A batched elevated launch's -EncodedCommand argument holds the profile's paths, so the golden carries '<ENCODED>' in argv and the decoded, path-normalised script lines in `script`"
    - "Safety channels are answered by the rig as Rust would for a plain tree (every target yes) and its remove handler deletes the requested targets from the profile, so the golden's `disk` after an uninstall is a fact about what was requested"

key-files:
  created:
    - src/backend/storeManagers/gog/__tests__/oracle/parsers.oracle.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/elevation.oracle.test.ts
    - src/backend/storeManagers/gog/__tests__/oracle/install.oracle.test.ts
    - src/backend/testUtils/gogOracle/installRig.ts
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/parsers/
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/elevation/
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/
  modified:
    - src/backend/__tests__/gogFixtureRedaction.test.ts

key-decisions:
  - "The golden shape of the install family is the 92-06 base shape: the TS answer is at result.returned (the plan's acceptance text said .result.status)"
  - "The batch cap vectors sit on 30000 and 30004, not 30001: a batch statement is 144 + 4*ceil(2n/3) characters, always a multiple of 4"
  - "gogFixtureRedaction FILES_FLOOR raised from 401 to 595, the measured tree (the dispatch asked for the floor to follow the tree)"

requirements-completed: [STO-02]

duration: 175min
completed: 2026-12-12
---

# Phase 92 Plan 11: golden/parsers, golden/elevation and golden/install Summary

The deployed GOG TypeScript's progress parser, its Windows elevation builders and its whole install family are now recorded as 105 + 349 vectors in 11 files + 72 goldens, byte-stable and leak-clean, for 92-13, 92-16, 92-21 and 92-23.

## Tracer

`progress--install-capture-title--recorded`: the real Mac download of the capture title, handed piece by piece to the real `GOGGame.onInstallOrUpdateOutput`. 9 of its 33 steps emit a `progressUpdate`; `source` is `real`. Committed on its own (`beea9c8701`) before anything was added to it, and its golden did not change when the rest of the family was added.

## Cases

**golden/parsers (105).** `progress--<dir>--recorded` for all 60 transcript directories (twins included, platform from the `--linux`/`--win32` suffix, action `updating` for `update-*`); the five Mac downloads add `line`, `whole`, `split-mid-line` and `crlf` (20); `carry-over--{interrupted-then-resumed, cleared-between-runs, held-fields-across-runs, two-apps}`; 14 `boundary--` cases (zero-percent refill, percent without done/total, the greedy `(\S+.)` speed capture, a double space, a three-digit-hour ETA, ETA not dd:dd:dd, Arabic-Indic and fullwidth digits, NBSP and U+3000 against `\S`, the five-field emit and reset, `Number('1,234')` for speed and for percent, a field cut across two pieces); 7 `resume--` cases (`first-total`, `fold`, `total-zero`, `rounding-edge-half-up`, `rounding-fraction-down`, `clear`, `two-apps`).

**golden/elevation (11 files, 349 vectors).** `toPowerShellLiteral`, `toPowerShellPathLiteral`, `toWindowsArgument` (75 string inputs each: every literal of both TS test files, then empty, backslash runs, tab, NBSP, U+2028, U+3000, U+FEFF, U+2018 to U+201C, `$()`, backtick, `[x]`, astral, relative `filePath`, no `Users` segment), `toStartProcessArgumentList`, `powershellCommandArgs`, `startProcessStatement`, `elevatedStartProcessArgs`, `gogUninstallStep`, `batchStatement`, `runElevatedSteps`, `runElevatedStepsWithRetry`. `gogUninstallerSwitches` has no file (it is inside `gogUninstallStep`).

**golden/install (72).** install 15, update 10, repair 5, import 6, uninstall 13, move 8, setup 11, redist 4. Named replays: `install--darwin--{capture-title, interrupted, resumed, folder-name-empty, private-branch-password}`, `install--win32--setup-failure-withdrawal`, `update--darwin--{capture-title, aborted, gog-redist}`, `repair--darwin--capture-title`, `import--darwin--{scratch-copy, empty-folder, app-id-mismatch}`, `uninstall--darwin--capture-title-layout`, `uninstall--win32--unins000-elevated`, 9 `setup--win32--` cases (the setupElevation.win32 scenarios and two edges), `setup--darwin--engine-{use, refused}`, `redist--darwin--{queue-element, push-adds, push-skips-existing}`. Move covers GNU rsync, openrsync, no rsync, a probe that times out, a partial transfer, a failing `mv`, and robocopy at exit 1 and 0; uninstall keep-saves covers around (settings), template (`<?INSTALL?>`), root and unreadable. A named test asserts the requested removal targets plus the gogdl manifest cover exactly the layout entries that are gone, and that nothing of the layout is left on disk.

## Floors

| family | cases | floor in code | MANIFEST |
|---|---|---|---|
| parsers | 105 | `PARSERS_FLOOR = 105` | `{ count: 105, floor: 105 }` |
| elevation | 11 files, 349 vectors | `ELEVATION_FLOOR = 11`, `ELEVATION_VECTOR_FLOOR = 349` | `{ count: 11, floor: 11, vectors: 349, vectorFloor: 349 }` |
| install | 72 | `INSTALL_FLOOR = 72` | `{ count: 72, floor: 72 }` |

`gogFixtureRedaction` `FILES_FLOOR` is 595 (was 401): `find fixtures -type f` measures 595 at this commit.

## Quirks (recorded as they are, each labelled `input.quirk`)

- (a) an aborted update answers `done` (`update--darwin--aborted`).
- (b) `folder_name: ''` is an error that follows a finished download and carries no error text (`install--darwin--folder-name-empty`: one `download` call, `{"status":"error"}`).
- (c) the redist push is not awaited (`redist--darwin--push-adds`, `push-skips-existing`). `getQueueInformation` and `addToQueue` are both called before the function's first await, so the observable difference is only the dropped promise.
- (d) not in the plan: `moveOnWindows` logs "Finished Moving" for a non-zero robocopy exit and an error for zero (`move--win32--robocopy`, `robocopy-exit-0`). Owed to 92-23 with (a) to (c).

Other facts the goldens pin that a port could miss: the real `install-interrupted` transcript exits 241 (the install answers `error` with `Process exited with code 241` and clears the resume baseline); a three-digit-hour ETA (`185:23:51`, as in the real capture) never fills the ETA field; `getCredentials` on a failing `auth` logs a `SyntaxError: Unexpected end of JSON input` before answering no credentials.

## Pause in the scripted runner

The scripted runner cannot express a pause (chunks, then an abort): a reply is chunks plus an exit, or an abort with no chunks. The killed-at-20% case is expressed by its real transcript instead (`install-interrupted`, exit 241, then `install-resumed` printing `Attempting to continue the download`), so `carry-over--interrupted-then-resumed` pins the fold (run 2's first update is 18.96 % against a parsed 0). No harness export was needed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The 30001 vector cannot exist**
- **Found during:** Task 2
- **Issue:** the plan asks for `statementLength` 30000 with one spawn and 30001 with one spawn per step. A batch statement is 144 fixed characters plus the base64 of the UTF-16LE script, so its length is always a multiple of 4: 30000 is reachable, 30001 is not.
- **Fix:** the cap vectors sit on 30000 (one spawn) and 30004, the first reachable length above it (one spawn per step), each in ASCII, CJK and astral. For the per-step fallback `statementLength` is the first spawn's statement (11149) and the new `batchLength` field is the 30004 the cap compared. For `batchStatement` the UTF-8 bytes of the statement equal its UTF-16 length (it is base64), so no vector has bytes above while units are at the cap; the CJK and astral vectors show instead that the cap is on the base64 text, not on the script.
- **Files modified:** elevation.oracle.test.ts
- **Commit:** 0150057de8

**2. [Rule 3 - Blocking] Result path in the acceptance text**
- **Found during:** Task 3
- **Issue:** the plan's acceptance criteria read `.result.status` and `.result.addToQueueTime`; the 92-06 base shape (and every earlier family) holds the answer at `.result.returned`.
- **Fix:** kept the base shape. The values hold: `install--win32--setup-failure-withdrawal` `.result.returned.status` is `error` with no entry in `.installed.after`; `update--darwin--aborted` is `done` with `input.quirk` set; `redist--darwin--queue-element` `.result.returned.addToQueueTime` is 1796990400000 and `params.appName` is `gog-redist`.
- **Commit:** 377494ee73

**3. [Rule 3 - Blocking] A file outside the plan's list**
- **Found during:** Task 3
- **Issue:** `src/backend/__tests__/gogFixtureRedaction.test.ts` carries the tree floor; the dispatch said to raise it relative to the measured tree when fixtures are added.
- **Fix:** `FILES_FLOOR` 401 to 595 with the comment extended.
- **Commit:** 377494ee73

**4. [Rule 1 - Bug] Recorded values that were not stable across runs**
- **Found during:** Task 3
- **Issue:** the encoded script of a batched elevated launch and the rig's wine-path answer carried the per-run temp profile path, so a compare run failed.
- **Fix:** `<ENCODED>` in argv with the decoded script lines path-normalised in `script`; the wine path answer is normalised before it is made a `Z:` path.
- **Commit:** 377494ee73

**Total deviations:** 4. **Impact:** the elevation cap sits at 30004 for the above-cap side; nothing else changes what a port is held to.

## Known Stubs

None.

## Threat Flags

None. T-92-50 holds: `guardInstallTokens` writes the branch password and credential sentinels as `<TOKEN>` in `runnerCalls`, `reply`, `delivered`, `result.execResults` and `input` only and throws `token leaked into <field>` elsewhere (a named test proves it throws); it never fired on a TS log. `grep -l oracle-branch-password golden/install/*.json` and `grep -l "$HOME"` both count 0; no elevation vector holds a `Users` segment.

## Owed forward

- 92-13: replay golden/parsers with `compared N floor N`, every transcript directory included; leave the floors alone.
- 92-16: check elevation.rs against every golden/elevation vector with a vector floor; replay setup-- and redist--. The above-cap vectors are 30004, not 30001 (see deviation 1); `batchLength` is the number the cap compared.
- 92-21 / 92-23: replay golden/install with `compared N floor N`; fix quirks (a)-(c), and (d) from this plan, each in its own commit with a `deltas.json` entry, or say why one stays parity.

## Self-Check: PASSED

- Commits `beea9c8701`, `0150057de8` and `377494ee73` are ancestors of HEAD.
- jest over `oracle/`, `gogOracle/` and `gogFixtureRedaction` (10 suites, 530 tests), `pnpm codecheck`, `pnpm find-deadcode` (PASS, 307 baselined), `prettier --check` and `eslint` over the four TS files, and a byte-identical rewrite of each family all pass.
- The three MANIFESTs match their folders (`parsers` 105, `elevation` 11, `install` 72); `git status` shows `harness.ts`, `.prettierignore`, `package.json` and `knip.jsonc` unchanged; no Rust file edited.
