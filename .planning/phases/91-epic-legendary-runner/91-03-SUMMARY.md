---
phase: 91-epic-legendary-runner
plan: 03
subsystem: testing
tags: [legendary, epic, transcripts, redaction, fixtures, capture, leak-test, fake-home]

requires:
  - phase: 91-02
    provides: the transcript case shape (chunks.json, meta.json exit) that gamelib-legendary-stub replays
provides:
  - "meta/captureLegendaryTranscripts.ts: `pnpm capture:legendary -- --list | --case <id> | --read-only`, the named real-profile arm"
  - "meta/legendaryRedact.ts: redactChunks, parserMatchCounts, leftoverLiterals and the placeholder set"
  - "src/backend/__tests__/legendaryFixtureRedaction.test.ts: the permanent leak scan over the crate fixtures"
  - "20 transcript cases of the bundled legendary 0.21.0 (19 real, 1 labelled synthetic) with MANIFEST.json, CAPTURE_TITLE.json and leak-hashes.json"
affects: [91-04, 91-05, 91-06, 91-07, 91-08, 91-09, 91-10, 91-11, 91-12, 91-13, 91-14]

actuals:
  tokens: 31000
  tasks: 2
  commits: 3
plan_head_before: 413a1f1968189ec1e9b798112a7bfedf88b71371
plan_head_after: f903ddaa6382cbefa39cf8d1d1ae4be5b35271d8

tech-stack:
  added: []
  patterns:
    - "capture tool: fresh createFakeHomeProfile per case, scratch copy of the real config, LEGENDARY_CONFIG_PATH at the copy, chunk-faithful data events, redact in memory, refuse on a match-count change or a leftover literal"
    - "leak test: rule-per-failure naming file and rule never value, hash of the account id in place of the id, planted self-tests, floored file count, env-handed literals"

key-files:
  created:
    - meta/captureLegendaryTranscripts.ts
    - meta/legendaryRedact.ts
    - meta/__tests__/legendaryRedact.test.ts
    - src/backend/__tests__/legendaryFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/leak-hashes.json
    - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/MANIFEST.json
    - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/CAPTURE_TITLE.json
    - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/ (20 case directories)
  modified:
    - package.json
    - .prettierignore

key-decisions:
  - "The capture runs each case in its own fake-HOME profile and carries a refreshed user.json forward in memory only, so a token refresh in one copy cannot leave the next copy holding a dead refresh token"
  - "The capture title is a65a0afe57db4cd1ae1d3f38e5c536a2 (Our Free World Demo, Windows build, 145,327,437 bytes): no owned base game has a real Mac build under 1 GiB"
  - "The leak test carries its own small literal scan instead of importing humbleOracle/literalScan, so it survives that helper's Phase 94 deletion"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "The capture tool and redaction: real-profile arm declared, chunk-faithful capture, redaction with match-count refusal and a final literal scan"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "meta/__tests__/legendaryRedact.test.ts (15 tests: each rule, progress line unchanged, equal match counts, straddling literal found)"
        status: pass
      - kind: integration
        ref: "pnpm capture:legendary -- --read-only (19 real cases captured, none refused)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The permanent leak test with hash, pattern, meta and planted self-tests, floor 43"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (17 tests, also run with the real display name and account id in the environment)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/fakeHomeIsolation.test.ts (the new meta spawn site passes the gate)"
        status: pass
    human_judgment: false
  - id: D3
    description: "Read-only and failure transcripts of legendary 0.21.0, and the default capture title"
    requirement: STO-01
    verification:
      - kind: command
        ref: "node check of MANIFEST.json count 20 equals floor 20, CAPTURE_TITLE.json names one app at 145,327,437 bytes (at most 1073741824)"
        status: pass
    human_judgment: false
  - id: D4
    description: "list-network-down is synthetic (labelled source synthetic, owedLive true); the live replacement is 91-HUMAN-UAT item 5"
    verification: []
    human_judgment: true
    rationale: "The real network-down failure text needs the network off for one command; owed under D-32a"
  - id: D5
    description: "The operator reads the committed transcripts before any push (the library list and info grant dates are in them)"
    verification: []
    human_judgment: true
    rationale: "Real redacted transcripts of a public fork are a one-way commitment once pushed; nothing is pushed overnight (D-32b)"

duration: 40min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 03: Transcript capture, redaction and the leak test Summary

**A real-profile capture tool and in-memory redaction that turned the bundled legendary 0.21.0's read-only and failure runs into 19 real, leak-tested transcripts plus one labelled synthetic case, with a permanent hash-and-pattern leak test and the default capture title chosen**

## Performance

- **Duration:** about 40 min
- **Tasks:** 2 (the first a tracer)
- **Commits:** 3 (one `.prettierignore` commit, as the plan asks, then one per task)
- **Files:** 49 changed in the plan (4 source, 2 config, 43 fixtures)

## Accomplishments

- `meta/captureLegendaryTranscripts.ts` declares and justifies the D-01/D-18 real-profile arm in its header: one `createFakeHomeProfile()` per case, `fs.cpSync` of the real `legendaryConfig/legendary` (skipping `tmp/`), `LEGENDARY_CONFIG_PATH` at the copy, `LANG=en_US.UTF-8`, stdin closed, the Node `data` events of each pipe recorded with arrival delays, `dispose()` in a `finally`. The real directory is only read: a sha of all 31 files was identical before the first capture and after both runs.
- `meta/legendaryRedact.ts` replaces the account id, display name, emails, tokens (`access_token`/`refresh_token` fields, `eg1~`, JWT shape, exchange codes), the launch `-AUTH_PASSWORD=`/`-epicusername=`/`-epicuserid=` values, the home directory, user name, scratch and repo paths with `<ACCOUNT_ID>`, `<DISPLAY_NAME>`, `<EMAIL>`, `<TOKEN>`, `<HOME>`, `<SCRATCH>`, `<REPO>`. The tool refuses to write a case when any per-pipe parser regex count differs between raw and redacted text, or when a literal survives in the bytes about to be written (this also catches a literal straddling a chunk boundary).
- `legendaryFixtureRedaction.test.ts` walks the whole fixtures tree: token and JWT shapes, emails, home paths (macOS, Linux, Windows), `displayName`/`account` values, launch auth parameters, the 32-hex hash against `leak-hashes.json`, and `meta.json` `legendaryVersion` and `source`. Each rule has a planted self-test, and the file count is floored at 43. It imports no legendary module.
- 20 cases under `transcripts/`: `status-offline-json`, `status-json`, `list-third-party`, `info-json-<app>` for 7 owned base games, `info-json-unknown-app`, `launch-dry-run-not-installed`, `eos-overlay-info`, `list-empty-config`, `status-json-expired-token`, `list-third-party-expired-token`, `auth-delete`, `cleanup`, and the synthetic `list-network-down`. `MANIFEST.json` is `{ count: 20, floor: 20 }`.

## Task Commits

0. **`.prettierignore` entry for the crate fixtures** - `be9423b03` (chore)
1. **Task 1: Tracer, one real `status --offline --json` case captured, redacted and leak-tested** - `2bab893fa` (feat)
2. **Task 2: The rest of the read-only and failure cases, the capture title and the floors** - `f903ddaa6` (feat)

## Assumption A1 findings (bundled 0.21.0 text against the TypeScript markers)

- `Stored credentials are no longer valid`: present in both expired-token captures (`[Core] ERROR: Stored credentials are no longer valid! Please login again.`). A1 holds for this marker.
- `Login failed, cannot continue`: present in `list-third-party-expired-token` (`[cli] ERROR: Login failed, cannot continue!`). Absent from `status-json-expired-token`, which ends `[cli] ERROR: Log in failed!` instead, so a `status` failure never carries it.
- `HTTP request for login failed`: not observed in any real run. Only the synthetic `list-network-down` carries it; the live capture is item 5 (owed).
- `Overlay enabled`: not observed. `eos-overlay info` printed `[cli] INFO: No Legendary-managed installation found.` because the operator has no Legendary-managed overlay, so the `Yes/No` line is owed to a run after the overlay is installed (91-04 or later).
- The five progress regexes and `Download size`: not exercised by a read-only run; the install capture in 91-04 settles them.
- A2 (does `launch --dry-run` print `-AUTH_PASSWORD`, `-epicusername`, `-epicuserid`): not settled. The only dry-run possible without an install fails with `[cli] ERROR: Game gamelibunknownapp is not currently installed!` (exit 1). The redaction and leak rules for those parameters are in place and planted-tested; the real dry-run comes with 91-04's install.
- Other shapes the parsers need to know: `info <unknown> --json` exits 0 with `{"game": null, "install": null, "manifest": null}`; an empty config makes `list` a Python traceback ending `ValueError: No saved credentials` plus a `[PYI-<pid>:ERROR] Failed to execute script 'cli'` line (exit 1); `status --json` prints one `[Core] INFO` line on stderr and the JSON on stdout.

## Decisions made overnight

- Capture title: `a65a0afe57db4cd1ae1d3f38e5c536a2` (Our Free World Demo), `platform: Windows`, 145,327,437 bytes. Rule recorded in `CAPTURE_TITLE.json`: owned base game, not installed, with the smallest `manifest.download_size` between 1 MiB and 1 GiB from up to eight candidates, a Mac build preferred when one is under the cap. The only Mac build under the cap was a 1130-byte content shell (`IrisContent`), so the 1 MiB floor was added and the Windows demo won. 91-HUMAN-UAT item 6 lets the operator override it.
- `capturedOn` records `macos-arm64` (as the RESEARCH example), with a separate `capturedDate`.
- The `MANIFEST.json` floor ratchets: each write sets `floor = max(previous, count)`.
- A refreshed `user.json` is carried to the next case in memory (never written) rather than re-copied from the real config.
- The synthetic `list-network-down` is built from the first line of the real expired-token `list` capture plus a `[Core] ERROR: HTTP request for login failed: ConnectionError(...)` line, exit code 1; `--case network-down` overwrites it only if the run actually prints that line.

## Deviations from Plan

**1. [Rule 3 - Blocking] The plan's prettier command names `.prettierignore`**
- **Found during:** Task 1 verify
- **Issue:** `npx prettier --check ... .prettierignore` exits with `No parser could be inferred`, so the plan's verify line cannot pass as written.
- **Fix:** checked every other written path (`meta/captureLegendaryTranscripts.ts`, `meta/legendaryRedact.ts`, `meta/__tests__/legendaryRedact.test.ts`, `src/backend/__tests__/legendaryFixtureRedaction.test.ts`, `package.json`); the `.prettierignore` change is verified by the `grep -c` line. The fixtures directory is ignored (`--file-info`: `ignored: true`).

**2. [Rule 1 - Bug] The first title pick chose a content shell**
- **Found during:** Task 2
- **Issue:** the smallest download under 1 GiB was `IrisContent`, 1130 bytes, not a game.
- **Fix:** a 1 MiB lower bound in `pickTitle`; `--read-only` re-run (all cases rewritten, leak test green again).
- **Committed in:** `f903ddaa6`

**Total deviations:** 2 auto-fixed (1 blocking verify command, 1 bug). **Impact:** none on scope.

## Issues Encountered

None beyond the two above.

## Verification Evidence

- `pnpm exec jest --runTestsByPath meta/__tests__/legendaryRedact.test.ts src/backend/__tests__/legendaryFixtureRedaction.test.ts src/backend/__tests__/fakeHomeIsolation.test.ts`: 39 pass. The leak test was also run with the real display name and account id in the environment: 17 pass.
- `pnpm codecheck`: clean. `npx prettier --check` over the five source paths: clean. `eslint` over the four TypeScript files: clean.
- `grep -rc '/Users/'` over the fixtures totals 0; `source` is `real` for 19 cases and `synthetic` for `list-network-down` (`owedLive: true`).
- Real config sha manifest (31 files) identical before and after; no stray `gamelib-legendary-capture-*` directory left in the temp folder.

## Owed

- 91-HUMAN-UAT item 5: `pnpm capture:legendary -- --case network-down` with the network off, to replace the synthetic case.
- 91-HUMAN-UAT item 6: operator confirms or overrides the capture title.
- Morning review before any push: the committed `list-third-party` and `info-json-*` transcripts list the operator's owned games and, for `info`, the grant date of each. They are redacted of identity, not of library contents.
- The three-OS CI run of anything depending on these fixtures (none yet): no push tonight.

## Known Stubs

`list-network-down` is deliberately synthetic and labelled (`source: synthetic`, `owedLive: true`); item 5 resolves it.

## Next Phase Readiness

91-04 installs `a65a0afe57db4cd1ae1d3f38e5c536a2` (Windows build) into a scratch folder and captures the progress, `Overlay enabled` and dry-run shapes this plan could not reach. The parser and oracle plans can replay the 20 cases now.

## Self-Check: PASSED

- Created files exist: `meta/captureLegendaryTranscripts.ts`, `meta/legendaryRedact.ts`, `meta/__tests__/legendaryRedact.test.ts`, `src/backend/__tests__/legendaryFixtureRedaction.test.ts`, `leak-hashes.json`, `MANIFEST.json`, `CAPTURE_TITLE.json`, 20 case directories.
- Commits `be9423b03`, `2bab893fa` and `f903ddaa6` are on `phase/91-epic-legendary-runner`; `git rev-list --count 413a1f196..HEAD` = 3 before this SUMMARY commit.
