---
phase: quick-261128-dtb
verified: 2026-11-28T00:00:00Z
status: passed
score: 5/5 must-haves verified
behavior_unverified: 0
---

# quick-261128-dtb Verification Report

**Goal:** a cloud-saves launch no longer sends `done`, `syncing-saves`, `done`; the todo is moved to completed.
**Re-verification:** No.

## Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Upload announced with `syncing-saves` alone, one final `done` | VERIFIED | `funnel/run.rs` (9e2ed9c6c) removes the `done` send before `syncing-saves`; the final `done` after the block is untouched. `a_cloud_saves_upload_sends_syncing_saves_without_a_done_first` passes (the five statuses on `funnel--saves-download-rejects-logs-and-goes-on`). |
| 2 | Funnel golden: 59 cases still replay, delta documented and applied | VERIFIED | `cargo test -p gamelib-launch --test funnel` gives 13/13 pass, including `golden_funnel_compared_at_its_floor` and `every_delta_has_a_reason_of_its_own`. `save-upload-sends-no-first-done` is present in `golden/funnel/deltas.json`. |
| 3 | single_flight cloud-saves case handled with `deltas.json` still `{}` | VERIFIED | `expected_events` in `single_flight.rs` drops the frontend `done` that sits right before `syncing-saves`, computed after the `bus` events are filtered out. That handles the recorded done, bus, syncing-saves sequence. The module doc names the delta. `golden/single_flight/deltas.json` is `{}`. `--test single_flight` passes 13/13, including `golden_single_flight_compared_at_its_floor`. |
| 4 | No recorded golden bytes changed | VERIFIED | `git diff a832fa684 HEAD` over `golden/` shows only `funnel/deltas.json` changed. No `expected/`, `cases.json` or `MANIFEST.json` edits. |
| 5 | Renderer keeps the card out of Playing during the upload | VERIFIED | `libraryState.ts` adds `'syncing-saves'` to the replace-entry list in `handleGameStatus`. The jest test `a game that ends into its save upload shows syncing-saves, then leaves on done` passes (playing, then syncing-saves, then done leaves the entry removed with one background refresh). All 52 tests in `libraryState.test.ts` pass. |
| 6 | Todo moved to `todos/completed/` with a Resolution section | VERIFIED | The file exists in completed, none in pending, and it has `## Resolution (quick 261128-dtb, 2026-11-28)`. |

## Anti-patterns

None found in the diff: no debt markers, no stubs.

## Human verification

None required. The renderer behaviour is covered by the hot-path jest test. A visual check of the card during a real upload would be optional.
