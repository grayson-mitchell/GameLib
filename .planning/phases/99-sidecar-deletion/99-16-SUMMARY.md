---
phase: 99-sidecar-deletion
plan: 16
subsystem: infra
tags: [release-workflow, packaging, codesign, notarization, jest, sidecar-removal]

requires:
  - phase: 99-sidecar-deletion
    provides: "99-15: a package that holds only gamelib-shell, and release-tauri.yml without sidecar steps"
provides:
  - "meta/noNodeInPackage.cjs: fails on a Node runtime or the sidecar in an unpacked package"
  - "release-tauri.yml: one inspection step per leg and a macOS signature step"
  - "Release and promote workflow headers that state what has been observed, with run ids"
affects: [99-18, 99-22, 99-27]

actuals:
  tokens: 9900
  tasks: 3
  commits: 4
plan_head_before: ea3131f6e62eb391f45bbfb65dcbe117f0365610
plan_head_after: 9e50dd4657f95bb15a666b88ff1201c281737ea1

tech-stack:
  added: []
  patterns:
    - "A package check needs a minimum file count per tree and a positive control, so it cannot pass by looking at nothing"
    - "Workflow wiring rules are a pure function over the parsed steps, so each mutation is a test case"

key-files:
  created:
    - meta/noNodeInPackage.cjs
    - meta/__tests__/noNodeInPackage.test.ts
    - meta/__tests__/noNodeInPackageWorkflow.test.ts
  modified:
    - .github/workflows/release-tauri.yml
    - .github/workflows/promote-updater-feed.yml
    - meta/__tests__/releaseWorkflow.test.ts
    - knip.jsonc

key-decisions:
  - "The default control is libnode when the running Node is a shared build: Homebrew's node is a 67 KB launcher with none of the needles"
  - "--min-files applies to each tree, not to their sum, so a full dmg cannot cover for an archive that did not unpack"
  - "The new steps follow the notarization diagnosis step, which existing tests pin directly after tauri-action"
  - "macOS floor 257 (half of 514); Linux and Windows floor 50 until 99-18 measures them"

requirements-completed: [RET-02, RET-03]

coverage:
  - id: D1
    description: "The inspector reports the sidecar in v0.15.6 and nothing in this code's debug app"
    requirement: RET-02
    verification:
      - kind: integration
        ref: "node meta/noNodeInPackage.cjs on the mounted v0.15.6 dmg (exit 1) and on GameLib.app (exit 0)"
        status: pass
      - kind: unit
        ref: "meta/__tests__/noNodeInPackage.test.ts (32 cases)"
        status: pass
    human_judgment: false
  - id: D2
    description: "Each release leg inspects the package it built"
    requirement: RET-02
    verification:
      - kind: unit
        ref: "meta/__tests__/noNodeInPackageWorkflow.test.ts (9 cases)"
        status: pass
    human_judgment: true
    rationale: "Nothing ran on a runner. The Linux and Windows paths and 7z are assumptions until the dry run of 99-18."
  - id: D3
    description: "The signed macOS leg verifies signature, Gatekeeper verdict and notarization ticket"
    requirement: RET-02
    verification:
      - kind: manual_procedural
        ref: "the step body run by hand with /bin/bash 3.2 on the v0.15.6 dmg (exit 0)"
        status: pass
    human_judgment: true
    rationale: "Run on this Mac, not on the runner."
  - id: D4
    description: "Both workflow headers state observed facts"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/releaseWorkflow.test.ts#the header does not claim that the pipeline never ran"
        status: pass
    human_judgment: false

duration: 20min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 16: Package inspection for a Node runtime Summary

**Each release leg now unpacks the package it built and fails on a Node runtime or the sidecar; on the real controls the inspector finds the sidecar in v0.15.6 and nothing in this code's app.**

## Performance

- **Duration:** about 20 min (the start time was not recorded; first commit 2026-12-24T01:47Z)
- **Completed:** 2026-12-24
- **Tasks:** 3 of 3
- **Files:** 3 created, 4 modified

## Real controls

| Target | Exit | Summary line |
| --- | --- | --- |
| v0.15.6 dmg, mounted read-only (positive) | 1 | `inspected files=521 bytes=269137621 findings=4 result=found` |
| Debug `GameLib.app` of this worktree (negative) | 0 | `inspected files=514 bytes=329613073 findings=0 result=clean` |

On v0.15.6 the four findings are all `Contents/MacOS/gamelib-sidecar`: the name, and the needles with counts 1, 1 and 6. The shell had none. The
control was Homebrew's `libnode.127.dylib` (the default on this Mac), which holds 1, 1 and 2.

The workflow's macOS step body, run by hand with `/bin/bash --noprofile --norc -eo pipefail` (3.2):

| Input | Exit | Result |
| --- | --- | --- |
| v0.15.6 dmg, and a `.app.tar.gz` made from the mounted image | 1 | `files=1040 findings=8 result=found` |
| dmg and archive made from this code's debug app | 0 | `files=1028 findings=0 result=clean` |
| no package | 1 | `expected exactly one file for .../dmg/*.dmg, found 0` |
| signature step body on the v0.15.6 dmg | 0 | `valid on disk`, `accepted`, `source=Notarized Developer ID`, `The validate action worked!` |

The Linux and Windows step bodies were run with a stand-in AppImage and a stand-in `7z`. That proves their shell logic only.

## Task Commits

1. **Task 1: the inspector** - `3326440e37` (feat)
2. **Task 2: inspection and signature steps** - `931d1865ff` (test, RED), `d145d8786e` (feat, GREEN)
3. **Task 3: headers** - `9e50dd4657` (docs)

## TDD Gate Compliance

Task 2: the RED run failed 9 of 9 before any step existed. Jest's console is not a format the classifier reads, so a scratch reporter wrote
jest's own results as JUnit XML; `check tdd-red-evidence` returned `RED_EVIDENCE_OK`. Semantic assessment: the target ran and failed on
`toEqual([])` because no inspection or signature step existed.

## Verification

- `noNodeInPackage.test.ts` 32 passed; removing any one of the three needles from the script fails 2 cases.
- Task 2 set 151 passed; 3 inspection steps; all 17 bash step bodies pass `bash -n`.
- Task 3 set, run with the other workflow tests: 333 passed. The stale-phrase grep matches nothing. All eight run ids in the two workflows
  exist (`gh run view`).
- Parsed steps before and after Task 3: all 25 release steps equal; 5 of 6 promote steps equal (see deviation 4).
- `pnpm find-deadcode` PASS, `pnpm codecheck` exit 0, `pnpm lint` PASS, `pnpm planning-gates` 12/12, prettier clean on the written files.
- Whole Meta project, run twice while two other agents used this Mac. The first run failed the six "live re-measurement" cases of
  `msvcCallbackBaseLayout.test.ts` (a file this plan does not touch; the cause was not captured). The second passed: 4665 passed, 29 skipped,
  170 of 172 suites, 2 skipped.

## Deviations from Plan

**1. [Rule 3 - Blocking] The default control is not always `process.execPath`**
- Homebrew's `node` is a launcher with none of the needles, so the default control proved nothing on this Mac.
- The script now takes the `libnode` the running Node loaded, and `process.execPath` when there is none. A test runs without `--control`.
- Commit `3326440e37`.

**2. [Rule 3 - Blocking] The steps are not directly after tauri-action**
- Two tests in `releaseWorkflow.test.ts` pin the notarization diagnosis step there. The new steps follow it, before the dev-vault step.
- Commit `d145d8786e`.

**3. [Rule 3 - Blocking] The `timeout-minutes` census changed**
- Two cases in `releaseWorkflow.test.ts` allowed a timeout on two steps only. Both now name the four new steps as well.
- Commit `d145d8786e`.

**4. The promote skip notice changed, although Task 3 says to change no step**
- The plan also asks for a neutral notice and for no `Electron-only` text. The notice was the only such text inside a step.
- It now reads `No latest.json asset on this release ($TAG); nothing to promote`. No other step differs. Commit `9e50dd4657`.

**5. Target directory**
- The plan's verify points at `../GameLib-gate-target`. This run used its own `../GameLib-gate-target-99-16`, deleted afterwards.

## Not confirmed

- Nothing ran on a runner. The Linux and Windows package paths, `7z` on the NSIS installer, `--appimage-extract` on the real AppImage, and
  the needles in the runner's Node are open until 99-18.
- The inspector does not open compressed files inside a package. The macOS app holds three, `base_library.zip` of the nile, legendary and
  gogdl runners.
- The signature step checks the app inside the dmg, not the copy inside `.app.tar.gz`.
- With signing enrolled but no notarization credentials the signature step is red. That is what the plan asks for.

## Issues Encountered

- A `git checkout -- <file>`, used once to restore a mutated script, ran the husky `post-checkout` hook (`pnpm i` and the helper download) in
  this worktree. No tracked file changed.

## For the orchestrator

- `meta/__tests__/tauriConf.test.ts` still has a test titled "an Electron-only release (no latest.json asset) skips quietly and stays green".
  Its assertions pass. It was left for the wording plan (99-27).
- This plan edits `meta/__tests__/releaseWorkflow.test.ts`; check for a merge overlap with 99-27.

## User Setup Required

None.

## Next Phase Readiness

99-18 can dry-run the steps; it already carries the task to correct paths and replace the floors of 50.

## Self-Check: PASSED

The three created files exist and all four commits are ancestors of HEAD.
