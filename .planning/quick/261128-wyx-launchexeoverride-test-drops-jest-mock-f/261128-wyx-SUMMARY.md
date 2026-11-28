---
phase: quick-261128-wyx
plan: 01
subsystem: testing
tags: [jest, backend-di-ceilings, nile]
key-files:
  modified:
    - src/backend/storeManagers/nile/__tests__/launchExeOverride.test.ts
status: complete
commits: 2
plan_head_before: 53c2ed877d863c62ed8819885226e78cbee7d2b4
plan_head_after: 787e4ea3bf97fd722e9c6a38bb3aaa04aca864af
---

# Quick 261128-wyx: launchExeOverride with no module mocks

Deleted the ten module mocks from the nile launchExeOverride suite. Collaborators now arrive through `createTestManagerDeps` overrides and instance spies, so `node meta/backendDiCeilings.cjs` passes.

## Commits
- d252d0039: delete the ten mocks, rewrite header comment
- 787e4ea3b: inject `sendFrontendMessage` and assert the `gameStatusUpdate`/`playing` message; 8 `require-await` warnings cleared

## Results
- Suite: 9 passed before and after (same names, no assertion changed; one assertion added).
- `node meta/backendDiCeilings.cjs`: PASS (exit 0). eslint `--max-warnings 0`: 0 (was 8 warnings). `pnpm codecheck`: clean. prettier: clean.
- No change to `meta/backendDiCeilings/` or `games.ts`; no `__mocks__` file.

## Deviations
None.

## Self-Check: PASSED
