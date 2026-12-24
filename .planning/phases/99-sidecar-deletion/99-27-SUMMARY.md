---
phase: 99-sidecar-deletion
plan: 27
subsystem: infra
tags: [ci, rust-test, cargo-workspace, jest, sidecar-removal]

requires:
  - phase: 99-sidecar-deletion
    provides: "99-15: the sidecar steps left rust-test.yml; 99-26: CI green on all three systems, safety, proc and multi-crate steps guarded by !cancelled()"
provides:
  - "rust-test.yml tests the whole workspace with one cargo test --workspace step"
  - "rustTestWorkflow.test.ts fails when that command is narrowed or the step is switched off"
  - "No meta/ or src-tauri/ configuration text describes a sidecar as present"
affects: [99-18]

actuals:
  tokens: 13551
  tasks: 2
  commits: 2
plan_head_before: ea3131f6e62eb391f45bbfb65dcbe117f0365610
plan_head_after: 924806e7fb42f620cf4c08be66d8393f0701ade7

tech-stack:
  added: []
  patterns:
    - "A CI command that must not be narrowed is pinned as a whole run line, not by the flags it should or should not hold"

key-files:
  created: []
  modified:
    - .github/workflows/rust-test.yml
    - meta/__tests__/rustTestWorkflow.test.ts
    - meta/__tests__/genIpcContract.test.ts
    - src-tauri/Cargo.toml
    - src-tauri/capabilities/default.json
    - meta/releaseTags.ts
    - meta/runTs.cjs
    - meta/buildSteamBridgeShims.ts
    - meta/updaterSigningKey.ts
    - meta/testUtils/fakeHomeProfile.ts
    - meta/genIpcContract.ts
    - meta/genI18nGolden.ts
    - meta/assembleRendererDist.ts

key-decisions:
  - "The test pins the whole run line, so --exclude, a target selector, a name filter or a folded extra line all turn it red, not only a missing --workspace"
  - "Comments outside the plan's seven files that described the sidecar as present were corrected too, because the second acceptance criterion covers every hit of the work list"
  - "The 'sidecar' owner literal in genIpcContract.ts stays: it is a code value, and no snapshot row uses it"

requirements-completed: [RET-02, RET-03]

coverage:
  - id: D1
    description: "CI runs cargo test --workspace --no-fail-fast, and narrowing it turns a repository test red"
    requirement: RET-03
    verification:
      - kind: unit
        ref: "meta/__tests__/rustTestWorkflow.test.ts (31 cases); planted --exclude and second if: in the real workflow"
        status: pass
      - kind: integration
        ref: "cargo test --workspace --no-fail-fast on macOS: 11637 passed, 0 failed, 11 ignored"
        status: pass
    human_judgment: false
  - id: D2
    description: "The new workspace step passes on the Windows and Linux legs inside its 60-minute limit"
    requirement: RET-02
    verification: []
    human_judgment: true
    rationale: "Nothing was pushed or dispatched. Only the next CI round (99-18) can show it."
  - id: D3
    description: "meta/ and src-tauri/ configuration no longer describe a sidecar as present"
    requirement: RET-03
    verification:
      - kind: other
        ref: "git grep over the work list, each of the 37 remaining lines read and classified"
        status: unknown
    human_judgment: true
    rationale: "No test asserts it; the classification below is a reading, and 3 lines are a code literal and its explanation."

duration: 17min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 27: One workspace test step, and the last sidecar wording Summary

**`rust-test.yml` now runs `cargo test --workspace --no-fail-fast` in place of a 46-crate `-p` list plus a shell step, pinned by a jest rule on the whole run line; the stale sidecar text in `meta/` and two configuration descriptions is corrected.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-12-24T01:45:35Z
- **Completed:** 2026-12-24T02:03:27Z
- **Tasks:** 2
- **Files modified:** 23

## Task Commits

1. **Task 1: The Rust job tests the whole workspace** - `e1a596baf8` (ci)
2. **Task 2: The last wording goes** - `924806e7fb` (docs)

## What CI runs now that it did not before

- **Crates: nothing new.** The old `-p` list (46) plus `gamelib-shell` named all 47 workspace members, so it was equal to the workspace, not only a subset. A crate added later is now covered without an edit.
- **Test targets: nothing new.** The shell package has one test target, its binary. The seven stub binaries gated by `required-features` are switched on by each crate's own dev-dependencies, under `-p` as well.
- **Run twice:** `gamelib-safety`, `gamelib-testutil` and `gamelib-proc` now run in their early steps and again in the workspace step.
- **Built differently:** the shell test binary is now built with features unified across the workspace. The Linux `cargo check --all-targets` is the only CI step left that builds the shell on its own feature set; on macOS and Windows no CI step does. Header note (g) of the workflow says so.

## Changed test-case count (D-06)

`meta/__tests__/rustTestWorkflow.test.ts`: **46 cases before, 31 after (-15)**. The per-crate cases and their mutations are gone. The safety, proc, order, timeout and clippy cases are kept. `meta/__tests__/genIpcContract.test.ts`: same count, four expected error strings and one test title changed.

## Verification results

| Check | Result |
| ----- | ------ |
| Task 1: Meta `rustTestWorkflow\|nodeRetired\|ciTriggerWiring` | 3 suites, 78 passed |
| Task 1: workspace command present; prettier on both files | pass |
| Planted `--exclude gamelib-shell` in the workflow | 2 failed, restored |
| Planted second `if:` on the step | 4 failed, restored |
| Task 2: Meta `capabilitiesDefault\|runTs\|nodeRetired\|fakeHomeIsolation` | 5 suites, 59 passed |
| `pnpm lint` | 0 errors |
| `pnpm find-deadcode` | PASS, 294 baselined findings |
| `cargo test --bin gamelib-shell` | 2173 passed, 0 failed, 2 ignored |
| `cargo test --workspace --no-fail-fast` (macOS) | 600 result lines, 11637 passed, 0 failed, 11 ignored, 7.5 min |
| Whole Meta project | 168 suites passed, 2 skipped; 4609 tests passed, 29 skipped |
| `pnpm codecheck`, `pnpm check:ipc-contract` | pass, up to date |
| `plutil -lint` on the edited plist | OK |

`Cargo.toml` and the `.plist` have no prettier parser, so prettier says nothing about them; cargo and `plutil` cover them.

### Acceptance criteria

- **Task 1, "holds `cargo test --workspace` and no ` -p gamelib-scan`":** the first half passes. The second **fails as written** and passes in intent: the one hit is `cargo build -p gamelib-scan-cli` in the codec-linkage step, which the plan keeps.
- **Task 1, "`--exclude` or an `if:` turns the test red":** pass, shown by planting both.
- **Task 2, "the capability diff is the description line only":** pass (1 line added, 1 removed; `permissions` identical).
- **Task 2, "each remaining hit is a wire name or history; say how many":** **37 lines remain, and not all of them are one of those two**:

| Lines | What they are |
| ----- | ------------- |
| 25 | History: past events, and `harvestStoreCorpus.ts` (12), which builds the sidecar of the tagged v0.8 to v0.10 releases |
| 5 | Wire names or the live file name `sidecarTransport.ts` |
| 4 | A different meaning: the `gamelib.mt.json` companion file (`machineFillGamelib.ts`, `i18nCatalogChurnGuard.ts`) |
| 3 | Neither: the `'sidecar'` owner literal in `genIpcContract.ts` and the comment that now explains it |

## Decisions Made

See `key-decisions`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] The workflow rule pins the whole run line**
- **Found during:** Task 1
- **Issue:** "`--workspace`, no `--exclude`" would still pass `--bin gamelib-shell`, a name filter or a folded extra line, against the must-have that narrowing turns a test red.
- **Fix:** exact run-line match with a mutation case for each.
- **Committed in:** `e1a596baf8`

**2. [Rule 2 - Missing Critical] Eleven more `meta/` files had text describing the sidecar as present**
- **Found during:** Task 2
- **Issue:** the plan lists seven files; its truth and second acceptance criterion cover every hit.
- **Fix:** comments corrected in `assembleRendererDist.ts`, `genI18nGolden.ts`, `genIpcContract.ts`, `genStoreTable.ts`, `hardcodedStringGate.ts`, `pruneStaleHelperBinaries.ts`, `signMachOResources.ts`, `steam-bridge-helper.entitlements.plist`, `steamFilesTypes.ts`, `tauriDevPreflight.cjs`, `verifyRunnerBundle.ts`, plus `testUtils/ipcSchemaFixtures.ts` and `testUtils/rustQuoteBalance.ts`. None belongs to 99-16 or 99-17.
- **One live string changed:** the generator's two-owners error now says "inbound schema", with its test assertions. Generated files are unchanged.
- **Committed in:** `924806e7fb`

**3. [Plan premise] The capability description was mostly correct already**
- Both sentences that name the sidecar are still true (the wire names, and the Phase 98.5 history). The stale phrase was "via the notification_show relay"; it now names `notification_show::show_notification`.

**4. [Instruction] Cargo target directory** was `GameLib-gate-target-99-27`, not the plan's path, and is deleted after this commit.

---

**Total deviations:** 2 auto-fixed, 1 premise correction, 1 instructed change.
**Impact on plan:** More comment edits than planned; no production behaviour changed.

## Issues Encountered

None in the code. One edit script stopped on a wrong assertion count (5 expected, 4 present) and the remainder was applied with the right one.

## Unconfirmed

- The Windows and Linux legs of the new command. The 60-minute step limit is judged in the CI round of 99-18. The last green run's Windows times (30 min multi-crate, 6 min shell) suggest about 36, but that was two commands, not this one.

## Left for others (outside this plan's scope, not changed)

- `vite.config.ts` line 167 still says `build/` holds "the SEA prep blob and the sidecar output".
- Rust sources still have 1017 lines naming the sidecar in 252 files. I did not classify them.
- `build/icon.png` is still in `bundle.resources`; my search of the Rust sources found no reader. Not confirmed as dead.
- `genIpcContract.ts` could drop the `'sidecar'` owner value and reject a schema entry with no native handler instead.

## User Setup Required

None - no external service configuration required.

## Next Phase Readiness

Ready for 99-18's CI round, which is the first run of the new command on all three systems.

---
*Phase: 99-sidecar-deletion*
*Completed: 2026-12-24*

## Self-Check: PASSED

SUMMARY.md exists; commits `e1a596baf8` and `924806e7fb` are ancestors of HEAD.
