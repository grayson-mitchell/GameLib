---
phase: 99-sidecar-deletion
plan: 26
subsystem: testing
tags: [ci, rust-test, windows, macos, linux, flaky-tests, tokio]

requires:
  - phase: 99-sidecar-deletion
    provides: CI Round 1 (99-CI-LOG.md), the Round 1 fixes of 99-14, the Windows work of 99-24, the deletion of src/backend in 99-13
provides:
  - "f28bf5b26c read green on macOS, Ubuntu and Windows (99-CI-LOG.md Round 3), the baseline before the workflows change"
  - Nine test-only fixes for tests that were wrong on Ubuntu or Windows, or that raced a plain thread
affects: [99-15, 99-18, 99-27]

actuals:
  tokens: 9027
  tasks: 3
  commits: 13
plan_head_before: 8d15a868ca346efe5ee83f205d51269aca26aedb
plan_head_after: 37563289cd224a6c8d611305f653911efefbba47

tech-stack:
  added: []
  patterns:
    - "A test that waits for work on a plain thread waits for the event or the registrant, never for a count of yields or a quiet spell"
    - "A paused tokio clock must not wait on a real child: on Windows the blocking pipe read stops the clock advancing"

key-files:
  created:
    - .planning/todos/pending/2026-12-24-dependabot-cannot-raise-http-cache-semantics-and-domutils.md
  modified:
    - .planning/phases/99-sidecar-deletion/99-CI-LOG.md
    - src-tauri/crates/gamelib-app/tests/golden_files.rs
    - src-tauri/crates/gamelib-launch/src/move_install.rs
    - src-tauri/crates/gamelib-legendary/tests/idle_bound.rs
    - src-tauri/crates/gamelib-legendary/tests/watcher.rs
    - src-tauri/crates/gamelib-safety/tests/golden_protected_roots.rs
    - src-tauri/crates/gamelib-sideload/tests/golden_launch.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_session_monitor.rs
    - src-tauri/crates/gamelib-steambridge/tests/session_rig/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/two_sessions.rs
    - src-tauri/crates/gamelib-steamlib/src/census.rs
  deleted: []

key-decisions:
  - "All five Round 2 reds were faults in the tests; no production code changed"
  - "The mv fallback move test is unix only: Windows uses move_on_windows and never runs that code"
  - "The operator chose to push twice (8d15a868ca, then f28bf5b26c); the executor pushed nothing"

requirements-completed: []
duration: 280min
completed: 2026-12-24
status: complete
---

# Phase 99 Plan 26: CI round before the workflows change Summary

**`f28bf5b26c` is green on macOS, Ubuntu and Windows after nine test-only fixes; CI has not read the 65 newer commits on local `main`.**

## Performance

- **Duration:** about 4 h 40 min, much of it waiting on GitHub runners and on the operator
- **Started:** 2026-12-23T20:15Z
- **Completed:** 2026-12-24T00:55Z
- **Tasks:** 3
- **Files modified:** 17

## Accomplishments

- Round 2 (`8d15a868ca`): macOS green, Ubuntu and Windows red with five causes. The Windows test step hung for 60 minutes, so
  25 crates and 10 `gamelib-legendary` targets had no Windows result.
- Round 3 (`f28bf5b26c`): every Rust step and the other four workflows green on all three systems. Everything Round 2 did not
  reach on Windows ran, `gamelib-steambridge` included.
- Totals in Round 3: macOS 11587 passed, Ubuntu 11557, Windows 10452, none failed.

## Task Commits

1. **Task 1: name the commit and run the seven push checks** - `996f6f86b0` (docs)
2. **Task 2: permission for the second push** - no commit. Answer: "Push, and one more".
3. **Task 3: read the round and fix what is left**
   - `2ef310ab9a` two_sessions waits for the held launch, not for 200 yields
   - `69a4422bf8` the session monitor replay waits for effects to release their names
   - `cf57d6decc` the paused-clock silent-child test can no longer hang
   - `bda29245e8` the legendary watcher test reads its registrant without cancelling first
   - `d35668f42a` protected-roots replay uses one separator
   - `1d06e09903` move tests use the host's mover
   - `54e2f054c4` files replay treats a Windows temp path as a Windows path
   - `ae54064cbc` census test expects the host separator
   - `a52bee35b9` the file-in-the-way case is asserted on unix only
   - `f28bf5b26c`, `07b93bc7f6`, `37563289cd` CI log rounds 2 and 3, five todos closed, one opened (docs)

## Acceptance criteria and must_haves

| Item | Result | Evidence |
| ---- | ------ | -------- |
| Task 1: `src/backend` has no tracked file at the pushed commit | met | 0 files at `8d15a868ca` and `f28bf5b26c` |
| Task 1: seven push checks green, fast-forward | met | Round 2 table; the verify passed before the push |
| Task 2: the operator decides the push | met | "Push, and one more" |
| Task 3: each OS leg has a run id and a conclusion | met | Rounds 2 and 3 |
| Task 3: every red row has an owner | met | Round 2 table; Dependabot has a todo |
| Task 3 done: all three systems known for the code the workflows are about to change under | **met for `f28bf5b26c` only** | local `main` has 65 commits CI has not read |
| Truth: one commit with waves 1 to 5, reds fixed, read on all three systems | met | `f28bf5b26c`, run 51460277477 |
| Truth: the push names that commit; no other plan changes files meanwhile | met for phase 99 | other sessions' quick tasks changed local `main`; none is in the pushed commit |
| Truth: a declined push writes `Round: not run` | not applicable | the push was accepted |
| Artifact: `## Round 2` with commit, run ids and results | met | 99-CI-LOG.md |
| Key link: a red in Round 2 is old | met | `99-15-PLAN.md` does not mention the log; use Round 3 as the baseline |
| Prohibition: no push without authority, no force, no skipped hook | met | both fast-forwards; the second push log records `pre-push: checks passed` |
| Prohibition: no workflow edited here | met | no change under `.github/` |
| Success: nothing pushed that the log does not name | met | Rounds 1 to 3 |

`pnpm planning-gates` passed 12 of 12. `.planning` is prettier-ignored (`--file-info`: `ignored: true`), so no format check
applies to the files written here.

## Deviations from Plan

**1. [Rule 1 - Bug] Four tests fixed that were not red in Round 2.** The legendary watcher race, the census separator and the
sideload case were found by running the cross-built Windows binaries under Wine. The session monitor's 5 ms quiet window was
found by slowing the steambridge crate's threads by 30 ms.

**2. A third CI round.** The plan expected Round 2 only. The second push, covered by the operator's answer, needed its own
record. macOS took three attempts: GitHub gave the first two no runner.

**3. Todos.** Besides the two proved by Round 2, Round 3 proved three more, and the Dependabot failures got a new minor todo.
No flaky-test todo was closed by this plan.

**4. Job logs and one polling command** were used where the plan names `gh run watch`.

**5. A hook ran in the worktree.** Undoing a temporary test edit with `git checkout` fired `.husky/post-checkout`, which ran
`pnpm i` (lockfile already up to date) and re-downloaded helper binaries. No tracked file changed.

## Limits

- **Compiled out on Windows:** 1162 tests that ran on Ubuntu, including 106 whole files (`move_install_real`, `two_sessions`,
  `golden_session_monitor`, `golden_launch_flow`, `session_reactions_rig` among them). `two_sessions`, the session monitor and
  the `mv` fallback test were checked on Ubuntu and macOS only. Most gates predate Round 1; 99-14 and this plan added some.
- **One green run does not prove a timing test fixed.** The `two_sessions` race never reproduced under load on macOS (0 of
  500 runs before and after). The evidence for its fix is that slowing the awaited thread fails the old test and not the new.
- **CI covers `f28bf5b26c`,** not the 65 newer commits on local `main`.
- **RET-02 stays Pending.** It is a phase requirement (no Node runtime or sidecar in the packages); this plan does not finish it.

## Known Stubs

None.

## Next Phase Readiness

- **Merge.** A dry run against local `main` conflicts in one file,
  `.planning/todos/completed/2026-12-20-cargo-deny-fails-on-serde-json-advisories.md` (both sides closed it).
  `gamelib-sideload/tests/golden_launch.rs` and `steambridge/tests/session_rig/mod.rs` changed on both sides and merge
  automatically; re-run them after the merge.
- **Three todos added on local `main`** cover tests this plan fixed. `overlay-idle-bound-test-hangs-every-windows-ci-leg` and
  `windows-ci-reds-in-move-install-and-golden-files` are answered by run 51460277477 (test faults, both). Only the
  `two_sessions` item of `exit-run-and-two-sessions-tests-depend-on-machine-speed` is done; its other three items are open.
- **99-15.** The plan's aim is that a red before the workflow change comes from the code alone. A CI round on the merged
  `main` would keep that; without it, a red after 99-15 may come from the workflow change or from those unread commits.

## Self-Check: PASSED

- The files listed under `key-files` exist, and `99-CI-LOG.md` has Rounds 2 and 3.
- The 13 commits from `996f6f86b0` to `37563289cd` are on the branch.
