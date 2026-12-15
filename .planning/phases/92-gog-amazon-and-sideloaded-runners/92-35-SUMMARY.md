---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 35
subsystem: gog-validation
tags: [gog, validation, review-dispositions, gap-closure, local-proof]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-27..92-34 gap-closure code (host-form helpers and replays, WR-01, WR-02, WR-04, WR-05, WR-06, the comet shutdown test fix) and 92-REVIEW.md"
provides:
  - "92-VALIDATION.md `## Local proof (92 gap closure)`: head, dirty paths, every command with its filtered result, every family's `compared N floor N`, the floor gate against b0f6d4c663, zero strays"
  - "92-VALIDATION.md `## Per-task map (92 gap closure)`: 25 rows for 92-27..92-36"
  - "92-HANDOFF.md `## Review findings (92-REVIEW.md)`: twelve dispositions, plus `## Gap closure notes (92-27..92-35)` and three new delta rows"
  - "three pending todos for IN-03, IN-04, IN-05"
  - "the IN-02 and three-OS-baseline carry-forward in 92.1-18-PLAN.md"
affects: [92-36, 92.1]

requirements-completed: [STO-02]

actuals:
  tokens: 5100   # chars/4 over the added lines of the net diff (about 20.5k chars, all .planning prose)
  tasks: 2
  # MEASURED: git rev-list --count 05b0236bb9..HEAD is 2, both 92-35 docs commits. No code changed, so no fix commit. The SUMMARY commit follows.
  commits: 2
plan_head_before: 05b0236bb9980fd0317c4c66e57ca4529a58b4cc
plan_head_after: 6ef90377038113442ea43e29d2a549e071179687

key-files:
  created:
    - .planning/todos/pending/2026-12-13-gog-setup-wine-step-failure-counts-as-finished.md
    - .planning/todos/pending/2026-12-13-gog-mirror-writer-spawn-failure-drops-frames.md
    - .planning/todos/pending/2026-12-13-gog-request-builders-interpolate-ids-unencoded.md
  modified:
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-VALIDATION.md
    - .planning/phases/92-gog-amazon-and-sideloaded-runners/92-HANDOFF.md
    - .planning/phases/92.1-gog-cut-over-and-ts-deletion/92.1-18-PLAN.md

key-decisions:
  - "The two clippy-ratchet warnings and the two shell-crate reds are recorded, not fixed: each is owned by a 92.1 commit or was red at 92 end, per the plan's scope rule"
  - "cargo test -p gamelib-proc was not run: 92-32's SUMMARY names no gamelib-proc change"

commits:
  - "b31290ce9d docs(92-35): the local proof of the gap closure and the per-task map (Task 1, tracer)"
  - "6ef9037703 docs(92-35): every 92-REVIEW finding has a disposition and an owner (Task 2)"
---

# Phase 92 Plan 35: the local proof and the review dispositions Summary

The gap head is proven green on this Mac with every floor held, and each of the twelve 92-REVIEW findings has a disposition and an owner; two clippy-ratchet warnings and two shell-crate tests are red and none is 92's.

## Commits

- `b31290ce9d` docs(92-35): the local proof of the gap closure and the per-task map (Task 1, tracer)
- `6ef9037703` docs(92-35): every 92-REVIEW finding has a disposition and an owner (Task 2)

No `fix(92-35)` commit: no red was caused by a 92 file.

## Local results (head `05b0236bb9`, working tree, three unrelated dirty `src-tauri` files)

| Command | Result |
|---|---|
| `cargo test -p gamelib-gog -p gamelib-gog-cli -p gamelib-launch` | 0 failed in every binary; 73 binaries and 918 passed in the part of the log `tail -120` kept, and the dropped head re-run on its own (lib 120, activity_registry 3, clear_cache 6, credentials_shutdown 1, credentials_stub 14, golden_argv 6, captures 5, output_transcripts 4) |
| `cargo test --bin gamelib-shell` | 1358 passed, 2 failed (`steamlaunch_dispatch_delete_route...` and `steamsvc_dispatch::...a_download_that_dies_mid_body...`), 2 ignored; neither is 92's |
| clippy workspace + `clippyRatchet.cjs` | FAIL, 2 warnings, both 92.1-owned: `import.rs:47` `enum_variant_names` (92.1-05, `6f1f24dfc5`) and `http_requests.rs:164` `dead_code` (92.1-16, `67d32f1182`); both already in `deferred-items.md` |
| `cargo fmt --check -p gamelib-gog -p gamelib-gog-cli` | exit 0 |
| `npx jest src/backend src/common meta` | 17566 passed, 43 skipped, 2 failed: `genI18nGateScope` A-17 (not 92's, same as 92 end) and `process/runner.test.ts` (66.1 timing test, passes alone under no load) |
| `pnpm codecheck`, `pnpm lint`, `pnpm planning-gates` | exit 0, exit 0, 13/13 |

## Floor table

| family | compared | floor |
|---|---|---|
| runner | 33 argv, 33 replay | 33 |
| auth | 49 | 49 |
| library | 32 core + 14 init + 47 reads = 93 | 93 |
| launch | 56 | 56 |
| hooks | 29 | 29 |
| parsers | 105 | 105 |
| elevation | 349 vectors, 18 `runElevatedSteps` | 80 vectors |
| install | 25, 32, 18 | 72 (MANIFEST) |
| saves | 61 | 61 |
| presence_playtime | 65 | 65 |
| transcripts | 60 (real through `run_gogdl`: 16) | 60 |
| captures | 2, 1, 40 | 2, 1, 40 |
| `http_requests` | 237 | 237 |

The floor gate against `b0f6d4c663` found none of the 19 `FLOOR` constants lowered; the ten MANIFEST files hold `count >= floor`; `FILES_FLOOR >= 725`; 0 backslash-named strays in the gog crate directory (30 before 92-31).

## Review dispositions (92-HANDOFF.md `## Review findings (92-REVIEW.md)`)

| finding | disposition | where |
|---|---|---|
| WR-01 | fixed | 92-33 |
| WR-02 | fixed | 92-34 |
| WR-03 | deferred | 92.1-05 (its todo `2026-12-13-gog-running-elevated-log-line-names-the-folders` is created there) |
| WR-04 | fixed | 92-27 |
| WR-05 | fixed | 92-33 |
| WR-06 | fixed | 92-27 |
| WR-07 | deferred | 92.1-16 (deletes `gogOracle/harness.ts`) |
| IN-01 | accepted | idle seam owed to a later op (D-13) |
| IN-02 | deferred | 92.1-18 (checklist line in its `<context>`) |
| IN-03 | todo | `2026-12-13-gog-setup-wine-step-failure-counts-as-finished` (medium) |
| IN-04 | todo | `2026-12-13-gog-mirror-writer-spawn-failure-drops-frames` (minor) |
| IN-05 | todo | `2026-12-13-gog-request-builders-interpolate-ids-unencoded` (minor) |

The three delta keys added since the 92-25 ledger (`gog-redist-update-abort-answers-abort`, `gog-playtime-drain-keeps-late-sessions`, `gog-playtime-drain-single-flight`) are in `## Deliberate behaviour changes`.

## Facts recorded for the handoff

- 92-28 was closed as superseded: 92.1-16 (`867a79c73e`) deleted the oracle test it targeted; no code change.
- 92-32 fixed the `shutdown_comet_stub` race in the test (`b36c9e7923`), from CI run 49218031543 (macos job; the ubuntu job aborted earlier in the shell crate). It is not re-proven on CI; 92-36 is the proof.
- The shell-crate `steamlaunch_dispatch_delete_route_...` test (`src/steamlaunch_dispatch.rs:2320`) fails on ubuntu and macos CI and is not 92's; it will keep the shell crate red for 92-36. The second shell test (`steamsvc_dispatch`, `src/steamsvc_dispatch.rs:2260`) was also red at 92 end.
- The clippy ratchet is red at HEAD from two 92.1 commits (above); on a pushed branch the CI clippy step will be red until 92.1 fixes them.
- Pushing needs `NODE_OPTIONS=--max-old-space-size=12288` for the full-heap prettier run; the bridgeSessionEnd DI-ceiling fix is quick `d3cd1fecfb`.

## Deviations from Plan

None - plan executed as written. One tooling note: the plan's `tail -120` filter dropped the head of the gog test log (including the `captures` lines); those binaries were re-run on their own and are recorded above. The gog test run took about 3 hours wall on this Mac because exec stalled behind `syspolicyd` while another session and a clippy run shared the machine.

## Known Stubs

None.

## Self-Check: PASSED
