---
phase: quick-261224-fja
plan: 01
subsystem: testing
tags: [jest, flake, runTs, fake-timers]
status: complete
commits: 2
plan_head_before: becc3813a8c2f24e2541ad7bc2c3a9708940718c
plan_head_after: 60ff89599d5344709f527ad609f40da24a62c39f
completed: 2026-12-24
key-files:
  modified:
    - meta/__tests__/runTsSignals.test.ts
    - meta/__tests__/rustSourceRules.test.ts
    - meta/__tests__/sharedBridgeBottleRetired.test.ts
    - meta/__tests__/fakeHomeIsolation.test.ts
    - src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx
---

# Quick task 261224-fja: runTs probe race and load flakes

The runTs signal tests now keep their probe and temp dirs in a per-test disposable profile and order T7/T8 by events.
The Steam login poll suite advances fake time without waiting on real timers. No production code changed.

## Commits

- `3af2269b62` test(quick-261224-fja): keep the runTs probe out of the tree and order T7/T8 by events
- `60ff89599d` test(quick-261224-fja): advance the Steam login poll suite without real timer waits

Branch `worktree-agent-a5af6f8c883e60d2b`, base `becc3813a8`. Not pushed or merged.

## Baselines reproduced at the base commit

- `__probe__` lines in `meta` and `src`: 8.
- Four Meta suites at background priority: 1 failed, 122 passed (T8: expected 143, received null), 31 s.
- Poll suite with `--testTimeout=2500`: 16 failed, 9 passed.

## Checks after the change

| Check | Result |
| --- | --- |
| `prettier --check` on the five files | pass |
| `__probe__` lines in `meta` and `src` | 0 |
| Four Meta suites, 5 runs at background priority | 123 of 123 each run, 9 to 11 s |
| T7 / T8 time at background priority | 542 ms / 441 ms |
| Poll suite with `--testTimeout=2500` | 25 of 25 |
| Poll suite, 3 runs at background priority | 25 of 25 each run |
| Component unchanged | yes |
| `pnpm codecheck` | exit 0 |
| `eslint` on the five files | 0 errors, 1 warning (the existing `QRCode` one) |
| `runTsSignals` + `updaterSigningKey` + `runTs` side by side | 3 suites, 29 of 29 |

## Mutation results (none committed)

1. T8 probe with the forwarded signal handlers never registered: T8 failed (expected 143, received null); the other 7
   passed. The signal assertion itself was not reached, because jest stops a test at its first failed expectation.
2. Component, `gen !== qrPollGenRef.current` return deleted from the QR poll tick: 2 failed, 23 passed ("does not redraw
   the dead challenge" and "overlapping QR ticks that both see the username sign in once").
3. Component, `clearQrRefreshTimer()` deleted from the QR `approved` branch: 1 failed, 24 passed ("an approved flow is
   not restarted by the auto-refresh while finalisation runs").

## Deviations from the plan

1. `advance()` also does `await Promise.resolve()` inside its `act`. The shape in the plan added a `require-await` lint
   warning. The Task 2 verify block and both component mutations were re-run on the final shape.
2. T7 has one added assertion, `expect(listRunTsDirs()).toHaveLength(1)`. It shows that the leak check reads the
   directory the wrapper really writes to, so the empty result elsewhere is not vacuous.
3. The commit trailer names Claude Sonnet 5.6, the model that did the work. The dispatch asked for Claude Opus 5.6.
4. The Task 2 commit was amended once (my own unpushed commit) to take in deviation 1.
5. This summary was written here, uncommitted, as the dispatch asked (the plan said not to write under `.planning/`).

## Side effects and skipped steps

- `.husky/post-checkout` runs `pnpm i` and `pnpm download-helper-binaries`. My `git checkout --` / `git restore` calls
  after the mutations fired it, and the first run downloaded the helper binaries from GitHub into this worktree. The
  tracked tree stayed clean.
- `graphify update .` was not run. No full jest run and no `pnpm lint` (the plan asked for neither).

## Self-Check: PASSED

Both commits are ancestors of HEAD; the only untracked file is this summary.
