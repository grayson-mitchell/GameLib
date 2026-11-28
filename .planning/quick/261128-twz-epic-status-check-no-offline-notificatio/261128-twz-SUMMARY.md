---
phase: quick-261128-twz
plan: 01
subsystem: gamelib-launch / Epic status check
tags: [epic, status-check, golden-delta, notification]
requires: []
provides:
  - "Callback::Unlisted: an unlisted Epic service is an unknown status (one fixed warn line, no notification, online answer)"
  - "golden/epic_status delta epic-status-unlisted-service-is-unknown, applied by a two-way guarded rule in the replay harness"
affects: [gamelib-launch]
tech-stack:
  added: []
  patterns: ["named, must-be-used golden delta guarded on both the golden's signature and the recorded input"]
key-files:
  created: []
  modified:
    - src-tauri/crates/gamelib-launch/src/prepare/epic.rs
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json
    - .planning/todos/completed/2026-11-25-epic-status-check-notifies-offline-when-the-component-is-missing.md
decisions:
  - "An absent component is an unknown status: no notification, one fixed-text warn line naming the service by constant, online answer (LD-1..LD-5)"
  - "The delta's recorded-side test treats a components string, or an array with no entry named for the service and no null entry, as unlisted; null entries are the TS TypeError path and stay out of it"
status: complete
completed: 2026-11-28
commits: 3
plan_head_before: 7ac70553cf5c30732d8605bd87fc001ed2de6ce4
plan_head_after: d759cc6456cd191456f9e5e66957caf3e81b68bb
actuals:
  tokens: 5000
  tasks: 2
  commits: 3
---

# Phase quick-261128-twz Plan 01: Epic status check, no offline notification for an unlisted service Summary

An Epic service the status page does not list now logs one fixed warn line and answers online with no "offline" notification, via a new `Callback::Unlisted` and a named, must-be-used golden delta.

## What changed

- `epic.rs`: new `Callback::Unlisted`; `Decision::Absent` (no entry named the service, empty list, or a `components` string) answers `Check { offline: false, callback: Some(Callback::Unlisted) }`; `epic_service_offline` logs `Epic status page does not list <service>, treating it as online for this launch/install check` (service = `EpicService::name()`, no URL) and shows nothing. Module, `Decision::Absent`, `Callback` and fn docs updated. The unit test is renamed `a_service_the_page_does_not_list_is_unknown_and_answers_online` and asserts the four inputs (still 7 tests in the module).
- `deltas.json`: second key `epic-status-unlisted-service-is-unknown`, with its reason. The first key is untouched.
- `tests/utils_pieces.rs`: `UNLISTED_DELTA`, `EPIC_DELTAS`, helpers `lists_no_such_service` and `unlisted_line` (the warn text is written in the harness, not imported). `replay_is_offline` and `replay_check` rewrite expectations only where the golden's notify-and-online signature and the recorded components list agree, and fail the case when only one holds. `callback_name` gained `unlisted`. The replay prints `golden epic_status: compared 70 floor 70 unlisted 5` and asserts both deltas are documented and used.
- The source todo is moved to `completed/` with a `## Resolution`.

The delta applies to exactly five cases: `epic-epic-games-store-component-absent`, `epic-epic-games-store-components-empty`, `epic-fortnite-component-absent`, `epic-rocket-league-component-absent`, and the `check` case `epicServiceStatus--checkepicserviceoffline-notifies-and-returns-false-when-the-component-is-absent`. `epic-epic-games-store-component-entry-without-name` still notifies and answers `true`. No recorded golden was edited. `golden_launch.rs` and `golden/prepare_launch/deltas.json` are untouched, and `every_golden_prepare_launch_case_replays` still passes (no prepare_launch case uses an absent exchange).

## Commits

- RED `8f07d1f98`: interface, renamed unit test, delta and harness; unit test and epic replay failed (`5 case(s) differ`) before GREEN.
- GREEN `c5179c813`: the `Decision::Absent` arm answers `Callback::Unlisted`, plus docs.
- `d759cc645`: todo closed with its Resolution (the Task 2 docs commit named by the plan).

## Verification

- Baseline before the first edit (HEAD `7ac70553c`, tree clean): full `cargo test -p gamelib-launch` 0 failed, `cargo fmt --check` exit 0, clippy `-D warnings` exit 0.
- After: `prepare::epic` 7 passed; epic replay prints `unlisted 5`; `the_status_request_is_one_json_get_and_the_offline_app_makes_none` and `every_golden_prepare_launch_case_replays` pass; full crate 0 failed targets; fmt exit 0; clippy finished with no diagnostics; `pnpm planning-gates` 12/12.
- This quick's `src-tauri/` commits touch exactly the three planned paths, with `deltas.json` the only fixture.
- `npx prettier --check` omitted on purpose: the `.rs` files have no prettier parser and `deltas.json` and the todo are prettier-ignored (`--file-info` confirmed).

## Deviations from Plan

None to the behaviour. Two small points:

1. **[Rule 3 - Blocking] Precondition wait.** The plan's Task 1 precondition (clean `gamelib-launch` tree) was unmet at dispatch because of quick tasks 261128-tot and 261128-thg. Waited with a bounded until-loop (under 15 minutes); the tree went clean at HEAD `70d03c19e` and the baselines were taken then.
2. **Recorded-side helper refinement.** The harness's "lists no such service" test also requires no `null` entry in the array. A `null` entry is the TS `TypeError` path (error answer, not a notification), so the simpler "no entry named the service" rule would have flagged those cases as a disagreement. It changes no count (`unlisted 5`).

The shared HEAD advanced during the run (other sessions committed); `rev-list` between `plan_head_before` and `plan_head_after` therefore shows 9 commits, of which 3 are this plan's.

## Known Stubs

None.

## Threat Flags

None. The new log line is `format!` over `EpicService::name()` only.

## Self-Check: PASSED

- FOUND: epic.rs, utils_pieces.rs, deltas.json, the completed todo; the pending todo is gone.
- FOUND commits: 8f07d1f98, c5179c813, d759cc645 (all ancestors of HEAD).
