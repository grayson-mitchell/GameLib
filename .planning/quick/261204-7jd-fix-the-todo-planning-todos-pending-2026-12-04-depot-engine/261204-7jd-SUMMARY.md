---
phase: quick-261204-7jd
plan: 01
subsystem: steam-depot, engine-bottles, drm-scan
status: complete
tags: [containment, path-traversal, twins, D-20]
requires: []
provides:
  - "segment-based containment in gamelib-depot is_contained, gamelib-engine is_inside, gamelib-scan contained_real"
  - "TS twins depotPaths.ts resolveContainedPath and twin.ts isInside on the same first-segment rule"
affects:
  - src/backend/sidecar/rendererPathGuard.ts (header claim now stale; filed)
tech-stack:
  added: []
  patterns: ["relative(...).split(sep)[0] === '..' (knownFixTwins.ts form)"]
key-files:
  created:
    - .planning/todos/pending/2026-12-04-ts-containment-checks-refuse-a-name-that-merely-starts-with-two-dots.md
  modified:
    - src-tauri/crates/gamelib-depot/src/post.rs
    - src-tauri/crates/gamelib-depot/tests/post.rs
    - src/backend/storeManagers/steam/depotPaths.ts
    - src/backend/storeManagers/steam/__tests__/depotPaths.test.ts
    - src-tauri/crates/gamelib-engine/src/bottles/paths.rs
    - src/backend/enginewine/twin.ts
    - src/backend/enginewine/__tests__/twinVectors.test.ts
    - src-tauri/crates/gamelib-scan/src/contain.rs
    - .planning/todos/completed/2026-12-04-depot-engine-and-scan-containment-refuse-a-name-that-merely-starts-with-two-dots.md (moved from pending/)
decisions:
  - "Depot, engine and scan containment compare path segments; a name that only begins with two dots is inside"
  - "Scan changes alone: its TS twin was deleted in 63-14 and stubRustScan already used the segment rule"
metrics:
  completed: 2026-12-04
actuals:
  tokens: 4000
  tasks: 3
  commits: 4
plan_head_before: f0fcd399361b653eed25643e8e82ddf321065fc5
plan_head_after: 9ed87f703b570012c7a652df50b6d1553a6770e9
---

# Quick 261204-7jd: depot, engine and scan containment compare path segments

The three remaining ported containment checks (depot `is_contained`, engine `is_inside`, scan `contained_real`) and
the two live TS twins (`resolveContainedPath`, twin.ts `isInside`) now refuse only a real `..` segment, so a file or
directory named like `..foo` / `..x` inside its root is accepted. No golden, vector or deltas.json changed.

## Commits

| Task | Commit | Message |
| ---- | ------ | ------- |
| 1 | c42cb6457 | fix(quick-261204-7jd): depot containment and its TS twin compare path segments |
| 2 | ef3c365f8 | fix(quick-261204-7jd): the bottle-path is_inside and its twin compare path segments |
| 2 | 837829a4b | fix(quick-261204-7jd): scan contained_real compares path segments |
| 3 | 9ed87f703 | docs(quick-261204-7jd): close the depot, engine and scan two-dot containment todo |

## RED evidence (at HEAD f0fcd3993, tests added first)

- `cargo test -p gamelib-depot --test post`: `FAILED. 51 passed; 1 failed`. `contain::a_name_that_only_begins_with_two_dots_is_inside`
  panicked at tests/post.rs:407 (unwrap on `PathTraversal { message: "downloadDepotFiles: rejected path-traversal filename \"..foo\" (escapes /install/root)" }`).
- depotPaths.test.ts: `Tests: 1 failed, 12 passed, 13 total`; `accepts a file whose name only begins with two dots (quick 261204-7jd)`
  threw `rejected path-traversal filename "..foo"`.
- `cargo test -p gamelib-engine --lib bottles::paths`: `FAILED. 3 passed; 1 failed`;
  `inside_means_strictly_below_the_root_after_resolving` at paths.rs:111 (the flipped `..x/y` line).
- `cargo test -p gamelib-scan --lib contain`: `FAILED. 8 passed; 1 failed`;
  `a_child_whose_name_only_begins_with_two_dots_is_inside` at contain.rs:177 (`r.real.is_some()`). The new control
  `a_file_outside_the_root_escapes_even_through_a_dotdot_segment` passed at HEAD, as planned.
- twinVectors `-t 261204-7jd`: `Tests: 1 failed, 24 skipped, 2 passed, 27 total`; `keeps a wineserver under <root>/..x`
  (`Received: null`). Both controls passed at HEAD.

## Depot guard mutation

With `is_contained`'s segment test replaced by `true`, `cargo test -p gamelib-depot --test post` gave
`FAILED. 51 passed; 1 failed`: `contain::traversal_rejected` panicked at tests/post.rs:399, the root-`..` line
`assert!(resolve_contained_path(Path::new(".."), "../x").is_err());`. Restored from the scratchpad copy; re-run
`ok. 52 passed`.

## Measured after (this Windows host)

- `cargo test -p gamelib-depot`: 0 failed/error lines, 18 ok lines (lib 84, post 52, golden 1).
- `cargo test -p gamelib-engine`: 0 failed/error lines, 21 ok lines (lib 174, fetch_replay 24, twin_vectors 9; every
  golden_* and other cfg(unix) binary runs 0 tests). `--lib bottles::paths`: `ok. 4 passed`.
- `cargo test -p gamelib-scan` + `-p gamelib-scan-cli`: 0 failed/error lines, 5 ok lines (scan lib 95).
  `--lib contain`: `ok. 9 passed`.
- `cargo fmt --check` over the three crates and `cargo +1.99.1 clippy --all-targets`: CLEAN.
- depotPaths.test.ts: `Tests: 13 passed, 13 total`.
- twinVectors `-t 261204-7jd`: `Tests: 24 skipped, 3 passed, 27 total`. Full file: `6 failed, 21 passed, 27 total`
  (the same 6 pre-existing Windows-local bottle replays as before).
- engineWineShimSchedule.test.ts: `Tests: 34 passed, 34 total`.
- Related-suites diffs (`--findRelatedTests`, before/after JSON): depotPaths.ts 118 suites, 17 failed before and
  after, 0 new failing suites (passed tests 2721 -> 2724); twin.ts 161 suites, 26 failed before and after, 0 new
  failing suites (passed tests 3400 -> 3403).
- `pnpm codecheck` exit 0; eslint and `npx prettier --check` over the four TS paths exit 0.
- Non-comment two-dot text-prefix greps over post.rs, paths.rs, contain.rs, depotPaths.ts, twin.ts: 0 each.
- `git status --porcelain` over depot `tests/fixtures`, engine `tests` and scan `tests`: empty.
- Census `grep -rnE "startsWith\('\.\.'\)" src ... | grep -v __tests__`: 23 (recorded in the new todo).
- `pnpm -s planning-gates`: `12/12 planning gates passed.`

## Deviations from Plan

None in the code. Two planning-time measurements were off and are recorded as measured:

- twinVectors.test.ts has 24 tests at HEAD, not 34 (the baseline JSON shows 24, with the same 6 pre-existing
  failures the plan names). So the filtered counts are `24 skipped`/`27 total`, not `34 skipped`/`37 total`.
- `cargo test -p gamelib-engine` prints 21 `test result: ok` lines, not 22: lib, 19 integration binaries
  (`tests/*.rs` count is 19) and doc-tests. Nothing was removed; 0 failed.

Formatting: `npx prettier --write` was run on twin.ts (it wrapped the widened `path` import) and on
twinVectors.test.ts before the checks.

## Owed to CI (not observed here)

- gamelib-engine's cfg(unix) golden_* binaries and the `bottle_twin` replay on rust-test.yml macos-latest and
  ubuntu-latest.
- gamelib-scan's unix-only symlink tests.
- The twinVectors bottle replays on ubuntu jest.

## Threat surface

No new surface. The relaxed rules still refuse a path outside the root, a real `..` segment, an absolute path and
the root itself; scan's non-Normal-component rule is stricter than before on that axis.

## Self-Check: PASSED
