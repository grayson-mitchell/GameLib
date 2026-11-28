---
phase: 91-epic-legendary-runner
plan: 05
subsystem: launch
tags: [epic, statuspage, major_outage, golden, delta, replay, rust]

requires: []
provides:
  - "the Rust Epic status check answers offline (with the offline notification) for a component status of `major_outage` as well as the literal `major`"
  - "the delta `epic-status-major-outage-is-offline` in golden/epic_status/deltas.json (D-27)"
  - "recorded/epic_status/live-components-2026-11-28: one live components.json response as hand-recorded evidence, with a NOTE.md naming source and date"
  - "folded todo 1 closed under .planning/todos/completed/"
affects: [91-06, 91-07, 91-08, 91-09, 91-10, 91-11, 91-12, 91-13, 91-14]

actuals:
  tokens: 11300
  tasks: 2
  commits: 2
plan_head_before: c7c0d196c62a40f7cc1d1b292aaacf9f4d798367
plan_head_after: 966e491c0c09abc64e0e2d98efc91c5a453b4f19

tech-stack:
  added: []
  patterns:
    - "a deliberate golden change is one named delta: the replay applies it to exactly the cases it names, checks the recorded input agrees with the case id, reuses the sibling TS-recorded notification as the expectation, and edits no TS-recorded expected file"

key-files:
  created:
    - src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status/live-components-2026-11-28/body-1.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status/live-components-2026-11-28/exchanges.json
    - src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status/live-components-2026-11-28/NOTE.md
    - .planning/todos/completed/2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline.md
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/epic.rs
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json

key-decisions:
  - "D-27: `major_outage` and the literal `major` are offline; `partial_outage`, `degraded_performance` and `under_maintenance` stay online"
  - "The Epic status replay lives in tests/utils_pieces.rs, so the delta is applied there, not in golden_launch.rs as the plan named"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "a Statuspage `major_outage` component holds installs and launches offline, with the same offline notification the TS showed for `major`"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-launch/src/prepare/epic.rs#only_major_and_major_outage_are_offline_and_notify"
        status: pass
      - kind: integration
        ref: "src-tauri/crates/gamelib-launch/tests/utils_pieces.rs#every_golden_epic_status_case_replays"
        status: pass
    human_judgment: false
  - id: D2
    description: "the change is one named delta, and no TS-recorded expected file changed"
    requirement: STO-01
    verification:
      - kind: integration
        ref: "src-tauri/crates/gamelib-launch/tests/utils_pieces.rs#every_golden_epic_status_case_replays (documented deltas == used deltas)"
        status: pass
      - kind: other
        ref: "git diff --stat c7c0d196c HEAD -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/expected (prints nothing)"
        status: pass
    human_judgment: false
  - id: D3
    description: "one live components.json response is recorded as evidence, with the three services listed and the answer by the rule asserted"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-launch/tests/utils_pieces.rs#live_components_response_lists_the_three_services_and_answers_by_the_rule"
        status: pass
    human_judgment: false
  - id: D4
    description: "the folded todo is closed with its resolution and the planning gates pass"
    verification:
      - kind: other
        ref: "pnpm planning-gates (12/12 passed)"
        status: pass
    human_judgment: false

duration: 14min
completed: 2026-11-28
status: complete
---

# Phase 91 Plan 05: Epic status `major_outage` is offline Summary

**The Rust Epic status check now answers offline, with the offline notification, for a Statuspage `major_outage` component, as the named delta `epic-status-major-outage-is-offline` over an untouched TS golden, with one live components.json response recorded as evidence.**

## Performance

- **Duration:** 14 min
- **Started:** 2026-11-28T11:15:00Z (approx.)
- **Completed:** 2026-11-28T11:30:00Z (approx.)
- **Tasks:** 2
- **Files modified:** 8

## Accomplishments

- `decide` in `epic.rs` counts `major_outage` and the literal `major` as offline and nothing else. The literal stays, so none of the ten recorded `major` cases changed answer. The module doc's "recorded quirk" paragraph is now a "deliberate change" paragraph naming D-27 and the delta; the unit test walks every status the golden holds plus the empty string.
- `deltas.json` has the third key, in the prose shape of the unlisted-service key. The replay applies it to exactly the three `*-status-major_outage` cases: offline true, and the notification the golden recorded for the sibling `*-status-major` case. The replay refuses the case if the id and the recorded status disagree, or if the golden's answer is not the TS's online-and-silent. The documented-equals-used delta check holds (three keys, three used).
- One live `components.json` response (fetched 2026-11-28, HTTP 200, 92 components) is a hand-recorded case with a `NOTE.md`. Its test asserts that `Epic Games Store`, `Fortnite` and `Rocket League` are listed, that every status is a documented Statuspage word and never the literal `major`, and that the check answers by the rule (online for `operational`), with one GET made, no notification and no log line. Nothing from the body is printed.
- The folded todo moved to `completed/` with a resolution (rule, delta key, evidence path, `partial_outage` stays online). Folded todo 2 was not re-planned (quick 261128-twz).

## Task Commits

1. **Task 1: tracer, `major_outage` is offline in the pure decision and the golden replay under its named delta** - `6a02032a6` (feat)
2. **Task 2: one live components.json response recorded, folded todo closed** - `966e491c0` (test)

**Plan metadata:** the docs commit that carries this file (docs: complete plan)

## Files Created/Modified

- `src-tauri/crates/gamelib-launch/src/prepare/epic.rs` - the major_outage rule, rewritten module doc and unit test
- `src-tauri/crates/gamelib-launch/tests/utils_pieces.rs` - the delta applied in `replay_is_offline`, the three-delta check, the live-case test
- `src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json` - `epic-status-major-outage-is-offline`
- `src-tauri/crates/gamelib-launch/tests/fixtures/recorded/epic_status/live-components-2026-11-28/` - `body-1.json`, `exchanges.json`, `NOTE.md`
- `.planning/todos/completed/2026-11-25-epic-status-check-only-treats-the-literal-major-as-offline.md` - closed todo with resolution

## Decisions Made

- D-27 as planned: offline exactly for `major_outage` and `major`.
- The live response holds no outage (every component is `operational`), so the `major_outage` wording rests on the documented Statuspage enum, and the todo, NOTE.md and test say so rather than claim an observed outage.

## Decisions made overnight

- None needed beyond the above. No checkpoint was reached, and no live operator step is owed by this plan. Three-OS CI is owed as for the whole phase; the local `cargo test -p gamelib-launch` (all green), `cargo clippy -p gamelib-launch --all-targets -- -D warnings` and `cargo fmt --check` stand in for it.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The Epic status replay is in `tests/utils_pieces.rs`, not `tests/golden_launch.rs`**
- **Found during:** Task 1 (read_first)
- **Issue:** The plan named `golden_launch.rs` for the delta application, its header list, the `grep -c` check and the live-case test. That file replays `golden/prepare_launch`; the `golden/epic_status` replay and its delta handling (`EPIC_DELTAS`, `epic-status-unlisted-service-is-unknown`) live in `utils_pieces.rs`. No prepare_launch case carries a `major_outage` exchange, so `golden_launch.rs` needed no change.
- **Fix:** Applied the delta, the three-key assertion and the live-case test in `utils_pieces.rs`. The plan's automated command `grep -c 'epic-status-major-outage-is-offline' ...golden_launch.rs` would print 0, so I ran it against `utils_pieces.rs` (it counts the delta's constant there) and ran `cargo test -p gamelib-launch --test utils_pieces` in place of `--test golden_launch`; `--test golden_launch` also passes (the whole crate is green).
- **Files modified:** `src-tauri/crates/gamelib-launch/tests/utils_pieces.rs`
- **Verification:** `every_golden_epic_status_case_replays` passes with three documented and three used deltas; `cargo test -p gamelib-launch` green.
- **Committed in:** `6a02032a6`, `966e491c0`

---

**Total deviations:** 1 auto-fixed (1 blocking, a wrong file name in the plan)
**Impact on plan:** None on scope. The same delta, the same cases, the same no-edit-to-TS-golden guarantee.

## Issues Encountered

- The plan's acceptance criterion "`golden_launch.rs` header names the delta" is moot for the reason above; the header of `utils_pieces.rs` names it instead.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None.

## Threat Flags

None. The new test reads a recorded body and prints nothing from it (T-91-15); the rule is pinned by the unit test over every status and the delta-applied replay (T-91-14); no package was installed (T-91-SC).

## Next Phase Readiness

- Every caller of `launch_epic_service_offline` (install queue, library refresh, launch) now holds offline on a real major outage. Nothing else in the phase depends on this plan.

## TDD Gate Compliance

Not a `type: tdd` plan.

---
*Phase: 91-epic-legendary-runner*
*Completed: 2026-11-28*

## Self-Check: PASSED

- FOUND: epic.rs, utils_pieces.rs, deltas.json, live-components-2026-11-28/{body-1.json,exchanges.json,NOTE.md}, the completed todo; the pending todo is gone
- FOUND commits: 6a02032a6, 966e491c0
- `git diff --stat c7c0d196c HEAD -- .../golden/epic_status/expected` prints nothing
