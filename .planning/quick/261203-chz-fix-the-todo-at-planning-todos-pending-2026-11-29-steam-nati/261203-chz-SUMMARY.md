---
phase: quick-261203-chz
plan: 01
subsystem: steam-library
tags: [steam, native-install, session-flags, golden-delta]
status: complete
commits: 5
plan_head_before: 103571be041a47665cdfd9dcc58d059620e01d73
plan_head_after: 63b19f40ede234eae5beb2a4f855b9319f025cfe
requirements: ["quick:261203-chz"]
key-files:
  modified:
    - src/backend/storeManagers/steam/gameSessionState.ts
    - src/backend/storeManagers/steam/__tests__/pollsRustBranch.status.test.ts
    - src-tauri/crates/gamelib-steamlib/src/session.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_session.rs
  created:
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/deltas.json
  moved:
    - .planning/todos/completed/2026-11-29-steam-native-in-flight-push-that-is-rejected-last-is-never-retried.md
actuals:
  tasks: 3
  commits: 5
---

# Quick 261203-chz: a rejected native in-flight End is sent once more

`TokenedInFlightMap` now resends an End that the transport rejected, once, with the same push object (so the old run's
token), and the todo is in `completed/`. Nothing was run live: the rejection that matters is a lost pipe frame, which
cannot be produced on demand.

## Commits

| Step | Hash | Message |
| ---- | ---- | ------- |
| TS RED | `5293f8d97` | test: a native in-flight End that is rejected is never sent again (RED) |
| TS fix | `26908ea31` | fix: send a rejected native in-flight End once more |
| Goldens | `0d75a6353` | test: the session goldens name the resent End as a delta |
| Todo | `03eee8cd4` | docs: close the rejected native in-flight push todo (the rename only) |
| Todo | `63b19f40e` | docs: record the resolution (the Resolution section) |

## Baselines (before the change, this Windows host)

- Five TS suites (`pollsRustBranch.status`, `gameSessionState`, `sessionShims`, `steamLibShimSchedule`,
  `steamLibPortComplete`): 5 suites, 136 passed.
- Eight neighbour suites: 863 passed, 116 skipped.
- `gamelib-steamlib`: 155 passed, 0 failed (given by the orchestrator after 261203-chy).

## RED, as seen

TS, five new cases in `pollsRustBranch.status.test.ts` (`a rejected End is sent once more`), 4 failed and 5 passed:

- case 1 (first End rejected, resend answered): pushes were `["begin","end"]`, the third `"end"` missing;
- case 2 (every End rejected): `Expected length: 2, Received length: 1` for the Ends;
- case 3 (newer run begins while the first End is unanswered): pushes `["begin","end","begin"]`, the resend with the old
  token missing;
- case 4 (`clear()` of two apps): each app's End list held one entry, not two;
- case 5 (a rejected Begin or Aborted is sent once) passed at HEAD, as a pin.

Rust: with `deltas.json` named and the replay holding the delta to the TS table's flags, but the translation still
dropping the rejected End, `golden_session_replays_every_case_in_every_delivery_order` failed with
`session--native-push-rejected-last-leaves-rust-in-flight step 0 app 1000: in flight, left: true, right: false`. The
translation then delivered the rejected End once more and the test passed. This is the old sender's model failing the new
expectation, not a Rust fix: `session.rs` has no code change.

## After

- Five TS suites: 141 passed (136 plus 5). Eight neighbour suites: 863 passed, 116 skipped (unchanged).
- `golden_session`: 3 tests pass; `golden session: compared 19 floor 19`; `delivery orders replayed 799`
  (`PERMUTATION_FLOOR` raised 798 to 799, the delta case went from one delivery to two).
- `cargo test -p gamelib-steamlib`: 156 passed, 0 failed (155 plus the new pin). `--test dispatch --test mirror`: 19 and
  11 passed.
- `prettier --check` and `eslint` on the two TS files clean; `pnpm codecheck` exit 0; `cargo clippy ... --test
  golden_session -D warnings` and `cargo fmt --check` clean; `pnpm planning-gates` 12/12.
- Under `golden/session` only `deltas.json` differs from `4c9fe3388`: the 19 recorded cases and `MANIFEST.json` are
  byte-identical.
- `session.rs`: documentation only (`//!` lines).

## Decisions

- The sender resends an End once, immediately, with no timer; the owner does not time a flag out (a native download has no
  install poll behind it, and a run token links to no poll, D-29).
- The resend reuses the push object built at the first send, never `this.tokens`, so it cannot carry a newer run's token.

## Deviations from Plan

- **Todo commit split in two (process slip, no content change).** The Task 3 commit was meant to stage the renamed file
  and its Resolution together. My `git add` listed the pending path, which no longer exists after `git mv`, so it failed
  and the first commit (`03eee8cd4`) held only the rename. The Resolution went in a second commit (`63b19f40e`) rather
  than an amend, as instructed. The plan said four commits; there are five.
- The ledger base `plan_head_before` was written by hand to `103571be0` (the HEAD when I started) after the RED commit,
  since the plan-commit ledger step was not run before the first commit. The value is the parent of the first commit.

No other deviations. Task 1's `deliver` helper and Task 2's `replay_case`/`replay_in_order` signature change (an
`is_delta` parameter) are as the plan described.

## Left open

- An End lost twice is logged (once per boot) and still leaves the flag until a later run of that app ends, or until
  GameLib restarts. A lost Begin or Aborted is still not resent.
- `graphify update .` was started after the last commit; its output is gitignored.

## Known Stubs

None.

## Self-Check: PASSED

All five commits found in `git log`; `deltas.json`, the moved todo and this file exist; `pending/` no longer holds the todo.
