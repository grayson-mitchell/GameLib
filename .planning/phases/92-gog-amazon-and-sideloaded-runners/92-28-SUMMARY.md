---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 28
subsystem: gog-oracle
tags: [gog, golden, zlib, jest, gap-closure, superseded]
status: complete

requires:
  - phase: 92.1-gog-cutover-and-ts-deletion
    provides: "92.1-16 (867a79c73e) deleted the GOG TypeScript, the eleven oracles and the gogOracle rigs; goldens and Rust replays stay"
provides:
  - "Gap item 3 of 92-VERIFICATION (jest red on library.oracle.test.ts, zlib bytes) closed by the oracle's deletion, not by the edit this plan described"
  - "Evidence that golden/library/init--darwin--manifest-restore-gen2.json is byte-identical to b0f6d4c663"
affects: [92-36]

requirements-completed: [STO-02]

actuals:
  tokens: 0
  tasks: 0
  # MEASURED: git rev-list --count 0ac33c3326..HEAD is 0 before the docs commit; no code changed.
  commits: 0
plan_head_before: 0ac33c3326bd4d4e6a8a9ad8db7aea1ef5ca2e58
plan_head_after: 0ac33c3326bd4d4e6a8a9ad8db7aea1ef5ca2e58

key-files:
  created: []
  modified: []

key-decisions:
  - "Did not restore src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts from history: 92.1-16 deleted it on purpose (D-19, D-20) and gogPortComplete.test.ts holds that deletion, so the plan's edit has no target"
---

# Phase 92 Plan 28: library oracle zlib independence Summary

**No code change: the file this plan edits no longer exists on main. 92.1-16 deleted the GOG TypeScript oracles, so the jest case that failed on ubuntu (test.yml 49049419964) cannot run there any more, and the golden is unchanged.**

## What happened

The plan was written against the 92 head `b0f6d4c663`, where `library.oracle.test.ts` compressed the synthetic gen-2 manifest at test time and the CI Linux zlib emitted different bytes than the Mac one that recorded the golden. Between that head and this plan's dispatch, commit `867a79c73e` (92.1-16, "delete the GOG TypeScript (D-19, D-20)") removed all eleven GOG oracle tests, the `src/backend/testUtils/gogOracle/` rigs and the rest of the TS store, keeping the goldens, `MANIFEST.json`, `deltas.json` and the Rust replays. `867a79c73e` is an ancestor of HEAD.

Checked on main at `0ac33c3326`:

- `src/backend/storeManagers/gog/__tests__/oracle/library.oracle.test.ts`: does not exist (`git log --all` shows its last touch is the 92.1-16 deletion).
- `src/backend/testUtils/gogOracle/`: does not exist.
- `GEN2_MANIFEST` / `manifest-restore-gen2` in `src` and `src-tauri` ts/rs sources: only the committed golden JSON and its Rust replays remain.
- `git diff --quiet b0f6d4c663 -- src-tauri/crates/gamelib-gog/tests/fixtures/golden/library/init--darwin--manifest-restore-gen2.json`: identical (the plan's T-92-150 mitigation holds trivially).

Re-creating the file to apply a zlib-independent edit would resurrect code the project deleted deliberately and trip `gogPortComplete.test.ts`, so neither task was executed. Task 1's acceptance (`deflateSync(` count 0, golden identical, case green) is met by absence for the first two and not applicable for the third; Task 2's inflate assertion has nothing to guard, since the recorded bytes now exist only in the golden JSON and are replayed by Rust, which does not compress at test time.

## Deviations from Plan

**1. [Rule 4 - premise gone] Plan not executed; closed by supersession**
- **Found during:** pre-task file read
- **Issue:** the target file and its harness were deleted by 92.1-16 after the plan was written.
- **Fix:** none to code. Recorded here so 92-VERIFICATION gap item 3 can be read as closed by deletion.
- **Files modified:** none
- **Commit:** none (0 task commits; only this SUMMARY and the state files)

## Known Stubs

None.

## Threat Flags

None.

## Notes for 92-36

The ubuntu proof the plan named (92-36's test.yml run) still has to show jest green; with the oracle deleted, the zlib case is no longer in the suite, so any remaining red there is a different cause.

## Self-Check: PASSED

- golden present and identical to b0f6d4c663: confirmed with `git diff --quiet`
- no task commits expected; `git rev-list --count 0ac33c3326..HEAD` was 0 at SUMMARY write
