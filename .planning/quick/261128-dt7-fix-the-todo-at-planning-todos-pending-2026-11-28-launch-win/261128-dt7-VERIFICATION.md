---
quick: 261128-dt7
verified: 2026-11-28T00:00:00Z
status: passed
score: 7/7 must-haves verified
---

# Quick 261128-dt7 Verification

Goal: a failing Wine check, wine-settings write or bottle-wine persist ends the launch like a failed engine step (blocker released, `done` sent, log closed), Err texts unchanged; todo moved to completed/.

## Truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | Rejected Wine check ends with the four-event release tail, Err `launch:wine-check:rejected` | VERIFIED | `end_before_launch` called on the Wine-check block Err arm in `funnel/run.rs`; test `a_wine_check_that_fails_to_answer_ends_like_a_failed_engine_step` passes |
| 2 | Failed wine-settings write, same tail, `launch:wine-settings-write:<word>` | VERIFIED | Inside the same async block, same Err arm; test passes |
| 3 | Failed persist (not `unavailable`), same tail; `unavailable` unchanged | VERIFIED | `escaped(persisted, "persist-bottle-wine")?` inside the block; test passes; golden persist cases still replay |
| 4 | Runner-parse exit goes through the same end | VERIFIED | The `ok_or_else` runner exit is inside the async block |
| 5 | Err texts byte-identical; 59 golden cases replay | VERIFIED | `golden_funnel_compared_at_its_floor` passes (59 cases) |
| 6 | No engine release added; comment says so | VERIFIED | Block comment in `run.rs` |
| 7 | Todo moved by git mv with Resolution section | VERIFIED | Absent from `pending/`; present in `completed/` with `## Resolution (quick 261128-dt7, 2026-11-28)` |

## Checks run

- `cargo test -p gamelib-launch --test funnel`: 8 passed.
- `--lib funnel::`: 22 passed.
- `--test single_flight`: 13 passed.
- `cargo fmt -p gamelib-launch --check`: exit 0.
- Clippy: not re-run; the summary claims clean.

## Deviation judgment: golden delta

Correct and honestly documented. The plan's premise ("no golden case covers these exits") was wrong. The case `launcher.engineStep--...-the-wine-check-runs-as-today-no-overlay-no-release` scripts no check answer, so its recorded `events.json` ends at the rejected `launch_check_wine_before_launch` event with nothing released. That is the real TS behaviour the fix deliberately changes. The delta `wine-check-failure-ends-like-an-engine-step-failure` follows the pattern of the existing deltas: the replay appends the engine-throws golden's four-event tail, retargeted to the case's app name. No `expected/`, `cases.json` or `MANIFEST.json` file was edited. The SUMMARY states the deviation, says the plan's no-fixture-edit guard held for the recorded transcripts but not for `deltas.json`, and says 58 cases replay byte for byte and the 59th replays through the delta. The delta is used (the floor test requires every delta to be used) and has its own reason (`every_delta_has_a_reason_of_its_own` passes).

## Gaps

None.
