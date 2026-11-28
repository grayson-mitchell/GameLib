---
phase: 91-epic-legendary-runner
plan: 04
subsystem: testing
tags: [legendary, epic, transcripts, lifecycle, install-progress, eos-overlay, fixtures, capture, fake-home]

requires:
  - phase: 91-03
    provides: the capture tool, legendaryRedact, the leak test, CAPTURE_TITLE.json and the 20 read-only cases
provides:
  - "meta/captureLegendaryTranscripts.ts: `--lifecycle` (one scratch profile, one config copy, the capture title installed, moved, imported and removed) and `--synthetic` (rebuilds the labelled synthetic cases from the real ones)"
  - "24 more transcript cases of the bundled legendary 0.21.0: 15 real, 9 labelled synthetic; MANIFEST.json count and floor 44"
  - "the real install progress stream (8 ETA blocks) every progress parser replays, and the real EOS size probe ending at its Download size line"
affects: [91-05, 91-06, 91-07, 91-08, 91-09, 91-10, 91-11, 91-12, 91-13, 91-14, 91-15, 91-16, 91-17]

actuals:
  tokens: 30000
  tasks: 2
  commits: 2
plan_head_before: 3359dbc926d7a08ee07df7b1076bb30c8eb3c683
plan_head_after: 3b4f5d26745c4e75a954c0397df6c53c47aa2cac

tech-stack:
  added: []
  patterns:
    - "capture tool: one `finishCase` (redact, per-pipe parser match-count refusal, final literal scan, write) shared by the read-only cases and the lifecycle steps"
    - "killWhen/stopAtKill run options: a run killed from inside the observer, as the TS aborts the EOS size probe, with the post-kill arrivals not recorded"
    - "synthetic cases are derived from committed redacted transcripts, so rebuilding them needs no network and no real config"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/ (24 case directories)
  modified:
    - meta/captureLegendaryTranscripts.ts
    - src/backend/__tests__/legendaryFixtureRedaction.test.ts
    - src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/MANIFEST.json

key-decisions:
  - "The lifecycle runs in one profile and one config copy, because each step needs the previous step's installed.json; every `--base-path` and move target is inside the profile and `dispose()` removes the copy and the install"
  - "The EOS size probe is killed at the first `Download size:` match and the chunks after the matching one are not recorded, so the case ends at its Download size line"
  - "Synthetic cases are built from committed, already-redacted transcripts, never from a live run"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "The real install progress stream of the bundled fork: 34 chunks, 8 ETA blocks, Download size line, redacted and leak-tested"
    requirement: STO-01
    verification:
      - kind: command
        ref: "node check of install-capture-title/chunks.json: 8 ETA lines, a Download size line (plan Task 1 verify)"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/legendaryFixtureRedaction.test.ts (17 tests, also with the real display name and account id in the environment)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The state-changing lifecycle (info, dry-run, repair, update, move, uninstall, import, sync-saves, abort) and the EOS size probe captured real; the EOS mutations and the failure shapes synthetic and labelled"
    requirement: STO-01
    verification:
      - kind: command
        ref: "plan Task 2 verify node check: nine named cases exist, MANIFEST count == floor == 44, eos-enable synthetic"
        status: pass
      - kind: command
        ref: "grep -rc '/Users/' over the fixtures totals 0; real config sha manifest (31 files) identical before and after"
        status: pass
    human_judgment: false
  - id: D3
    description: "The synthetic cases carry invented wording for lines only the unsafe commands print (eos remove/enable/disable, the Overlay enabled Yes line, the MemoryError traceback, the EGL sync error)"
    verification: []
    human_judgment: true
    rationale: "A live capture of those lines needs a real overlay change or a real failure; owed under D-28 and D-32a"

duration: 45min
completed: 2026-11-29
status: complete
---

# Phase 91 Plan 04: The lifecycle, EOS probe and synthetic transcripts Summary

**A `--lifecycle` capture mode that installed, repaired, moved, imported, aborted and uninstalled the free Our Free World Demo in a scratch fake-HOME profile and turned the bundled legendary 0.21.0's output into 15 real and 9 labelled synthetic transcripts, including the real 8-block install progress stream and the EOS size probe cut at its Download size line**

## Performance

- **Duration:** about 45 min (the install is 11 s of wall clock; the rest is reading the fork's output)
- **Tasks:** 2 (the first a tracer)
- **Commits:** 2 task commits, then this summary
- **Files:** 51 changed (2 source, 1 test, 48 fixtures)

## Accomplishments

- `--lifecycle` copies the operator's `legendaryConfig/legendary` once into a `createFakeHomeProfile()` (skipping `tmp/`), checks free disk is at least three times the title's download (T-91-11), installs `a65a0afe57db4cd1ae1d3f38e5c536a2` into `<profile>/installs` with the TS argv order and runs every later step against the same copy. The scratch profile (copy, install, moved folder, aborted partial, overlay path) is removed by `dispose()`; the tool logs only its file name.
- The real install stream is 34 chunks: header lines, `Install size`, one chunk holding `Download size: 138.60 MiB (Compression savings: 33.0%)` plus the `Reusable size` and `Downloads are resumable` lines, then 8 `= Progress ... ETA: hh:mm:ss` blocks each split across two or three chunks, then `Finished installation process`. A stdout block `Legendary update available!` follows.
- The real EOS size probe is killed at the first `Download size:` match (`stopAtKill`), so the case ends at that line and its exit is `SIGTERM`. The prompt `Do you want to install the overlay? [Y/n]:` and the `resource_tracker` warning that arrived after the kill are not recorded.
- Nothing real touched the EOS overlay beyond the unconfirmed size probe, and nothing other than the one capture title was installed.

## Per-case source table (24 new cases; the 20 from 91-03 are unchanged)

| Case | Source | Why |
|------|--------|-----|
| install-capture-title | real | the tracer: the progress stream the parsers replay |
| info-json-installed | real | `info --json` of the installed title (has `install` filled) |
| launch-dry-run-no-bottle | real | `launch --dry-run` with no `--wine` on a Windows title: exit 1, CrossOver's missing default bottle `Legendary` |
| launch-dry-run-installed | real | `launch --dry-run --wine /usr/bin/true`: reaches `Launch parameters:` (exit 0) |
| repair-capture-title | real | `Verification progress` on stdout, then `Download size is 0 ... Exiting...` |
| update-capture-title | real | no update pending: `Download size is 0, the game is either already up to date or has not changed. Exiting...` |
| update-progress-synthetic | synthetic | no update was pending, so the progress shape is the install block relabelled |
| move-skip-move | real | files renamed by the tool, then `move <app> <base> --skip-move` |
| uninstall-keep-files | real | `uninstall -y --keep-files` |
| import-capture-title | real | `import <app> <moved dir> --with-dlcs --platform Windows` |
| sync-saves-accept-path | real | `Got 0 remote save game(s)` (the demo has no cloud saves) |
| uninstall-capture-title | real | `uninstall -y` of the imported install |
| install-unknown-app | real | `Could not find "gamelibunknownapp" in list of available games`, exit 1 |
| import-missing-folder | real | `Specified path ... does not exist!` on stderr, exit 0 |
| install-aborted | real | install killed (SIGTERM) after its first ETA chunk, into a fresh scratch base |
| eos-install-size-probe | real | killed at its Download size line (247.00 MiB; install size 625.41 MiB) |
| eos-install | synthetic | the real probe header plus the install progress block; a real `eos-overlay install -y` never ran (D-28) |
| eos-remove, eos-enable, eos-disable | synthetic | a real remove/enable/disable edits a prefix, the registry or the overlay and never ran (T-91-13); wording approximate |
| eos-info-enabled-yes, eos-info-enabled-no | synthetic | the real `[cli] INFO:` prefix with the upstream `Overlay enabled:` wording; the operator has no Legendary-managed overlay |
| install-memory-error | synthetic | real install header plus an invented `MemoryError:` traceback, for the retry rule |
| egl-sync-error | synthetic | an `ERROR` line on stderr for `toggleGamesSync`; wording invented |

Totals: 15 real, 9 synthetic (all `owedLive: true`, each with a `note`). With 91-03's 20, MANIFEST.json is `{ count: 44, floor: 44 }` and the leak test floor is 91 files.

## Assumption findings (bundled 0.21.0 against the TypeScript regexes)

- A1, the five progress regexes and `Download size`: all hold. `ETA: hh:mm:ss`, `Downloaded: N MiB`, `Download\t- N MiB` and `Disk\t- N MiB` each appear once per progress block (8 blocks in the install). The `Download size:` line is `Download size: 138.60 MiB (Compression savings: 33.0%)` and `Download size: 247.00 MiB` for the overlay, and the regex `([\d.]+) MiB` matches both. The first ETA chunk carries only the `= Progress` line: `Downloaded` is in the following chunk and `Download\t-` and `Disk\t-` in the one after that (the parser's partial-value accumulation across chunks is real, Pitfall 1 confirmed).
- A2, which launch parameters the fork prints: `launch --dry-run` prints `Launch parameters: <wine> '<exe>' ...` with these parameter names: `-AUTH_LOGIN`, `-AUTH_PASSWORD`, `-AUTH_TYPE`, `-EpicPortal`, `-epicapp`, `-epicdeploymentid`, `-epicenv`, `-epiclocale`, `-epicsandboxid`, `-epicuserid`, `-epicusername` (names only; the values of `-AUTH_PASSWORD`, `-epicusername` and `-epicuserid` are `<TOKEN>`, `<DISPLAY_NAME>`, `<ACCOUNT_ID>` in the committed case). `-AUTH_LOGIN=unused` and `-AUTH_TYPE=exchangecode` are constant public words. The line is followed by `Working directory:` and `Environment overrides: CX_BOTTLE=Legendary`. Without `--wine` on this Mac the dry run stops earlier at the CrossOver bottle error, with no parameters.
- `import` of a path that does not exist exits 0 and reports only `[cli] ERROR: Specified path ... does not exist!`, so the TS `^.*ERROR:.*$` check, not the exit code, is the failure signal (matches the plan's reading).
- `Overlay enabled` is still not observed in real output (no Legendary-managed overlay); the Yes and No lines are synthetic.
- The title's real download size: 145,327,437 bytes in the manifest, `Download size: 138.60 MiB` printed (install size 206.36 MiB). Final real-config shas unchanged.

## Task Commits

1. **Task 1: Tracer, the lifecycle mode and the real install progress transcript** - `20fc89160` (feat)
2. **Task 2: The rest of the lifecycle, the EOS probe and the labelled synthetic cases** - `3b4f5d267` (feat)

## Decisions made overnight

- Install platform is the title's `Windows` (CAPTURE_TITLE.json): no Mac build of an owned title is under the cap. No CrossOver bottle exists, so `launch-dry-run-installed` passes `--wine /usr/bin/true` (a real, harmless wrapper) to reach the parameters, and the bottle failure is kept as its own real case `launch-dry-run-no-bottle`.
- `install-aborted` and `uninstall-capture-title` run in the order uninstall then abort (the plan lists abort first). legendary treats an installed title differently from a fresh one, so the abort needs the title not installed; the final real `uninstall -y` therefore runs on the imported install and the abort goes into a fresh base afterwards. The partial folder stays in the profile until `dispose()`.
- The EOS probe's post-kill arrivals (the `[Y/n]` prompt and a `resource_tracker` warning) are not recorded, so the case ends at the Download size line as the plan's acceptance says.
- Synthetic cases are derived from the committed redacted transcripts (`--synthetic`), not from a live run; the synthetic wording for lines only unsafe commands print is approximate and labelled.
- The precondition fallback (no CAPTURE_TITLE.json or no `user.json`) is not implemented as synthetic lifecycle cases: both existed, so the tool exits 2 with the owed message instead. Not exercised.
- 91-HUMAN-UAT.md is a gate contract (Tests 1-7), not an item list, so the owed live captures below are recorded here, not appended to it.

## Deviations from Plan

**1. [Rule 3 - Blocking] The dry run did not reach the launch parameters**
- **Found during:** Task 1 (first lifecycle run)
- **Issue:** `launch <app> --dry-run` on the installed Windows title exits 1 at CrossOver's missing default bottle, so assumption A2 (which auth parameters are printed) could not be settled.
- **Fix:** kept that run as `launch-dry-run-no-bottle` and added `launch-dry-run-installed` with `--wine /usr/bin/true`; the lifecycle was re-run and all cases rewritten (an 11 s download).
- **Files modified:** meta/captureLegendaryTranscripts.ts, the two launch cases
- **Commit:** `20fc89160`

**2. [Rule 1 - Bug] The EOS probe recorded what arrived after the kill**
- **Found during:** Task 1 review of the first run
- **Issue:** the case ended with the interactive prompt and a Python shutdown warning, not at its Download size line.
- **Fix:** `stopAtKill` stops recording at the chunk that tripped `killWhen`.
- **Commit:** `20fc89160`

**3. [Plan order] abort and final uninstall swapped** (see Decisions made overnight).

**Total deviations:** 2 auto-fixed (1 blocking, 1 bug) and 1 ordering change. **Impact:** none on scope; `launch-dry-run-installed` is a real case with `--wine` in its argv, not the bare plan form.

## Issues Encountered

None beyond the above. No stray `gamelib-legendary-capture-*` directory, no legendary process left, and the real config's 31-file sha manifest identical before and after both lifecycle runs. The copy's token was not refreshed (`token refreshed in the copy: false` both runs), so the real refresh token was not invalidated.

## Verification Evidence

- `pnpm exec jest --runTestsByPath src/backend/__tests__/legendaryFixtureRedaction.test.ts`: 17 pass, also with the real display name and account id in the environment; `fakeHomeIsolation.test.ts`: 7 pass.
- Plan Task 1 and Task 2 verify commands: node checks pass (8 ETA lines; nine named cases exist; count == floor == 44 >= 30; `eos-enable` synthetic). `npx prettier --check` over the two TypeScript paths is clean; fixtures are prettier-ignored. `eslint` over both TypeScript files clean; `pnpm codecheck` clean.
- `grep -rc '/Users/'` over the fixtures totals 0.

## Owed

- A live `eos-overlay info` with a Legendary-managed overlay for the real `Overlay enabled: Yes/No` line, and live enable/disable/remove/install wording (needs a real overlay change; D-28).
- A real update with a pending update (the demo had none), to replace `update-progress-synthetic`.
- A real `MemoryError:` traceback and a real EGL sync failure, to replace the two invented ones.
- The three-OS CI run of anything depending on these fixtures: no push tonight (D-32b). Morning review of the committed transcripts before any push, as noted in 91-03: they list the operator's title name `Our Free World Demo` and its install and manifest sizes, redacted of identity.
- The legendary update banner (`0.21.1 available`) is in the stdout of three cases; the replay must tolerate trailing stdout.

## Known Stubs

The nine synthetic cases above are deliberate and labelled (`source: synthetic`, `owedLive: true`, with a `note`).

## Next Phase Readiness

The parser and oracle plans can replay 44 cases: the install, repair, update and aborted-install progress streams, the import and uninstall flows, the dry-run parameters and the EOS probe and info shapes.

## Self-Check: PASSED

- Created files exist: 24 new case directories under `src-tauri/crates/gamelib-legendary/tests/fixtures/transcripts/` (44 in all), the modified tool, test and MANIFEST.
- Commits `20fc89160` and `3b4f5d267` are on `phase/91-epic-legendary-runner`; `git rev-list --count 3359dbc92..HEAD` = 2 before this SUMMARY commit.
