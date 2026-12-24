---
phase: 99-sidecar-deletion
plan: 15
subsystem: infra
tags: [tauri, packaging, ci, release-workflow, jest, sidecar-removal]

requires:
  - phase: 99-sidecar-deletion
    provides: "99-13: src/backend gone; 99-26: CI green on all three systems before the workflows changed"
provides:
  - "A package that holds one program, gamelib-shell; no externalBin, no Node build step"
  - "release-tauri.yml, rust-test.yml and test.yml without sidecar steps"
  - "meta/__tests__/nodeRetired.test.ts, the source-side return gate"
affects: [99-16, 99-18, 99-27, sidecar-convention-wording]

actuals:
  tokens: 48900
  tasks: 2
  commits: 3
plan_head_before: 7373aca7c948a31be12cdf21e22578b050b4744e
plan_head_after: f97debf3876c3c3468b14791dbd7c95e9e956d31

tech-stack:
  added: []
  patterns:
    - "A return gate is pure detectors over the tracked listing and parsed configuration, each with a planted case"

key-files:
  created:
    - meta/__tests__/nodeRetired.test.ts
  modified:
    - src-tauri/tauri.conf.json
    - package.json
    - pnpm-lock.yaml
    - knip.jsonc
    - meta/knip-baseline.txt
    - .github/workflows/release-tauri.yml
    - .github/workflows/rust-test.yml
    - .github/workflows/test.yml
    - meta/__tests__/releaseWorkflow.test.ts
    - meta/__tests__/releaseItadKey.test.ts
    - meta/__tests__/packagingConfig.test.ts
    - meta/__tests__/tauriConf.test.ts
    - meta/__tests__/fakeHomeIsolation.test.ts
    - src/common/types/sidecarTransport.ts
    - README.md

key-decisions:
  - "The gate reads git's tracked listing, so an untracked leftover on one machine does not fail it (the plan's RET-03 assumption); the old test used existsSync for its deleted files"
  - "pgrep stays in knip.jsonc: the two capture scripts still call it"
  - "READY_SENTINEL is removed: its only readers were the deleted files; the three wire names are kept"

requirements-completed: [RET-02, RET-03]

coverage:
  - id: D1
    description: "The debug macOS package builds with no Node build step and holds only gamelib-shell"
    requirement: RET-02
    verification:
      - kind: integration
        ref: "tauri build --debug --bundles app; ls GameLib.app/Contents/MacOS"
        status: pass
    human_judgment: false
  - id: D2
    description: "nodeRetired.test.ts turns red when a retired file, package, script, externalBin, jest project or sidecar CI step returns"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/nodeRetired.test.ts (19 cases); planted src/sidecar/index.ts run"
        status: pass
    human_judgment: false
  - id: D3
    description: "The packaged debug app starts to the library window and quits from its menu"
    requirement: RET-02
    verification:
      - kind: manual_procedural
        ref: "debug app with a throwaway profile: window capture, process list, terminate request"
        status: unknown
    human_judgment: true
    rationale: "Start and library window were confirmed. The menu Quit item was not clicked: the executor has no Accessibility permission."
  - id: D4
    description: "The changed workflows run in CI"
    verification: []
    human_judgment: true
    rationale: "Nothing was pushed or dispatched. Only the jest wiring tests read the workflows."

duration: 32min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 15: Sidecar removed from source, package and CI Summary

**The macOS debug package now holds one program (`gamelib-shell`), no workflow builds or checks a sidecar, and `nodeRetired.test.ts` fails if one comes back.**

## Performance

- **Duration:** about 32 min
- **Started:** 2026-12-24T01:05:49Z
- **Completed:** 2026-12-24
- **Tasks:** 2
- **Files changed:** 29 (533 lines added, 3501 removed)

## Task Commits

1. **Task 1: A packaged app that holds one program** - `7e55990d36` (feat, one commit)
2. **Task 2: The return gate** - `a37b08049f` (test, RED), `f97debf387` (feat, GREEN)

## The other two machines, after pulling

Delete these untracked leftovers in each checkout, then run `pnpm install`:

- `src-tauri/binaries/` (its `.gitignore` is gone, so an old `gamelib-sidecar-<triple>` shows as untracked; do not add it)
- `build/main/`
- `build/node-dist/`

`build/preload/`, `build/sea-config.json` and `build/sidecar-prep.blob` are also leftovers of old builds, if present.
The main checkout on this Mac was not touched; the orchestrator handles it after the merge.

## Fate of removed test cases (D-06)

| Test file | Case | Fate |
|-----------|------|------|
| `buildSidecarSea.test.ts` | all | Deleted with `meta/buildSidecarSea.ts`, the only code it tested |
| `sidecarExitCheck.test.ts` | all (T1-T9) | Deleted with `meta/sidecarExitCheck.ts` |
| `itadKeyDefine.test.ts` | both | Deleted with the bundle script; the `__ITAD_API_KEY__` ban stays in `rustSourceRules.test.ts` |
| `releaseWorkflow.test.ts` | four target-triple cases | Deleted: no `sidecar_triple` or its env var |
| `releaseWorkflow.test.ts` | SEA step precedes tauri-action | Deleted: no SEA step |
| `releaseWorkflow.test.ts` | prune removes every SEA/Electron intermediate | Deleted: the step removes none |
| `releaseWorkflow.test.ts` | SEA step env has no `ITAD_API_KEY` | Deleted: no SEA step |
| `releaseWorkflow.test.ts` | fail-fast precedes the SEA step | Now "precedes the Tauri build step" |
| `releaseWorkflow.test.ts` | prune runs after the SEA build | Now "after the renderer build" |
| `releaseWorkflow.test.ts` | Intel Mac rule | Kept for `--target` |
| `releaseItadKey.test.ts` | sidecar step carries no key; mutation putting it back | Deleted: no sidecar step |
| `releaseItadKey.test.ts` | fail-fast order | Kept, before the Tauri build |
| `packagingConfig.test.ts`, `tauriConf.test.ts` | `externalBin` value | Now "`externalBin` is absent" |
| `fakeHomeIsolation.test.ts` | smoke script is scanned (one assertion) | Deleted; `EXEMPTIONS` is empty |
| `sidecarBackendAbsent.test.ts` | stub imports nothing; planted import detector | Deleted; the detector had no other user. The rest moved into `nodeRetired.test.ts` |

With `EXEMPTIONS` empty, the three exemption cases in `fakeHomeIsolation.test.ts` pass with nothing to check, as the plan asked.

## The gate

No live file broke a rule, and none of the listed packages is still in use.
Beyond the plan's lists, the command rule also matches the seven deleted `meta/` file names and `smoke:exit-check`, and reads job and workflow `env`.
The jest project case reads the configs through a plain `node` subprocess, because Meta's module resolution does not take their extensionless `tsconfig` require.

It does not read `.github/actions/*/action.yml`, and it does not inspect a built package.

## TDD Gate Compliance

RED `a37b08049f`: stub detectors, the eight planted cases fail on their assertions; `check tdd-red-evidence` returned `RED_EVIDENCE_OK` (TAP written by a temporary reporter outside the repository).
GREEN `f97debf387`: 19 of 19 pass.

## Verification

| Check | Result |
|-------|--------|
| Meta jest, final tree | 4624 passed, 29 skipped, 0 failed (168 suites, 2 skipped) |
| `pnpm codecheck` | exit 0 |
| `pnpm find-deadcode` | PASS, 294 baselined findings |
| `pnpm lint` | production PASS, tests PASS |
| `cargo test --bin gamelib-shell sidecar_absent` | 63 passed, 0 failed |
| `vite build`, `tauri build --debug --bundles app` | exit 0, no `src-tauri/binaries/` present |
| `ls GameLib.app/Contents/MacOS` | `gamelib-shell` only |
| `tauri.conf.json` and `rust-test.yml` in one commit | yes, `7e55990d36` |
| `pnpm-lock.yaml`, `knip-baseline.txt` added lines | 0 and 0 |
| Gate with planted `src/sidecar/index.ts` | fails and names the file; `git status -- src` empty afterwards |
| `prettier --check` on the written files | pass |

Running app: library window shown with a fresh profile; `pgrep -fl gamelib` listed the app and its own `--gamelib-reaper` re-exec of the same binary, nothing else.
A system terminate request logged `quit (Dock Quit): started` and `exit finished in 0 ms`, and both processes exited.

## Deviations from Plan

**1. [Rule 3 - Blocking] `READY_SENTINEL` removed.** `find-deadcode` reported it as a new finding once its readers were deleted. `src/common/types/sidecarTransport.ts`, in `7e55990d36`.

**2. [Rule 1 - Bug] README named a removed command.** Its build steps ran `pnpm build:sidecar-sea`. Removed them, the Node sidecar line in the signing section, and two stale sidecar sentences about `tauri:dev`. In `7e55990d36`.

**3. [Rule 1 - Bug] Workflow comments that had become false** in `release-tauri.yml` and `rust-test.yml` were corrected. In `7e55990d36`.

`rustTestWorkflow.test.ts` needed no change, and the other steps keep their `if: ${{ !cancelled() }}` guards.
For the Rust check, `src-tauri/target` was briefly a link to the gate target directory, then removed.

## Issues Encountered

`gsd-tools windows append` refused: the table in `.planning/WINDOWS.md` already disagrees with its JSON for row 3.
The menu Quit item below is therefore not in the ledger. I did not edit the file.

## Unconfirmed

- Menu Quit (Cmd+Q) in the packaged app.
- The three changed workflows in CI, and the Windows and Linux packages.
- That building twice gives the same program list: built once; no step writes into the source tree.

## Left for later plans

- `CLAUDE.md` and the `gamelib-conventions` skill still describe the sidecar exit contract, `smoke:sidecar` and the smoke-script exemption.
- Comments in `meta/runTs.cjs`, `releaseTags.ts`, `buildSteamBridgeShims.ts`, `updaterSigningKey.ts` and `testUtils/fakeHomeProfile.ts` still name deleted files; 99-27 lists them.
- The prune step's one remaining removal, the Linux arm64 `comet`, has no jest case (none before this plan either).
- `graphify update .` ran in the worktree only; the main checkout's graph needs its own run after the merge.

## Known Stubs

None.

## Next Phase Readiness

99-16 can inspect a package that should hold one program.

## Self-Check: PASSED
