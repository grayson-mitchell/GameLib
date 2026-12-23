# Phase 99: CI log

One `## Round N` section per CI round. Round 1 comes from plan 99-01; later rounds come from 99-26 and 99-18.

## Round 1

**The push gate FAILS on this commit: `pnpm lint` exits 1 (one error), so the `.husky/pre-push` hook would refuse a push of it.**

Commit: 9b501f1c060df58f797be9166a69d290b9a59db9

Run on 2026-12-23 on macOS (arm64), in the plan's own worktree after `pnpm install --frozen-lockfile`, `pnpm build:sidecar-sea`
and `pnpm exec vite build`. Node 22.23.4, pnpm 10.28.0, cargo 1.99.1. Nothing was pushed, tagged or dispatched.

The local remote-tracking `origin/main` is `26050b1473`; this commit is 1217 commits ahead of it and 0 behind (not fetched in
this task). The plan measured 958 at `200bbb0706`.

### Pre-push checks

| Check                               | Exit | Note                                                          |
| ----------------------------------- | ---- | ------------------------------------------------------------- |
| `pnpm codecheck`                    | 0    |                                                               |
| `pnpm lint`                         | 1    | 1 error, 232 warnings; production scope passes, tests fails   |
| `pnpm prettier`                     | 0    |                                                               |
| `pnpm i18n --fail-on-update`        | 0    | run alone; left no change in the tree                         |
| `pnpm find-deadcode`                | 0    |                                                               |
| `pnpm boundaries`                   | 0    |                                                               |
| `pnpm steam-line-ceiling`           | 0    |                                                               |
| `pnpm backend-di-ceilings`          | 0    |                                                               |
| `pnpm gameinfo-narrowing-ceiling`   | 0    |                                                               |

The one lint error: `src/frontend/state/__tests__/SteamRequestNotice.test.ts:259:9`,
`@typescript-eslint/no-unnecessary-type-assertion`. It is item 6 of
`2026-12-23-six-red-checks-on-main-found-by-the-98-3-validation.md`. No phase 99 plan names that file, so as planned nothing
fixes it. `lint.yml` is expected to be red on this commit for the same reason (inferred, not yet run).

### Rust workspace tests

`cargo test --workspace --no-fail-fast -j 10` from `src-tauri/`, private cargo target: exit 0. 599 test result lines,
11538 passed, 0 failed, 11 ignored.

| Crate | Target | Test name | Tracked by |
| ----- | ------ | --------- | ---------- |

No failed Rust tests on this Mac.

Reds listed in pending todos that did **not** reproduce in this run (macOS only; Linux and Windows are not measured):

| Todo                                                                  | What passed here                                                                 |
| --------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `2026-12-23-six-red-checks-on-main-found-by-the-98-3-validation.md`   | Rust items 2 to 5                                                                |
| `2026-12-19-steam-delete-route-rust-test-fails.md`                    | `steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record`    |
| `2026-12-20-rust-ci-test-failures-outside-phase-92-2.md`              | the named macOS tests, and the named Linux and Windows tests as run on macOS     |
| `2026-12-19-depot-long-outage-fetch-test-flakes-under-load.md`        | `a_long_outage_after_fetching_began_demotes_no_host` (flaky; one pass)           |
| `2026-12-17-steambridge-redist-no-crossover-reap-test-intermittent.md` | `redist::tests::no_crossover_install_skips_the_kill_but_still_reaps` (flaky)   |

### One jest case checked beside the plan

The plan expected `test.yml` to be red for `src/backend/__tests__/shellLogCategoryOnly.test.ts`. That suite passes on this
commit (45 of 45); `25f3f946aa` changed the failing log line. No other jest suite was run.

### Not run in this round

The CI-only steps that are not among the nine checks (for example the clippy ratchet, the rest of jest, `smoke:sidecar`,
`cargo deny`) were not run locally.
