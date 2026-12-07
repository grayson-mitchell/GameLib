---
phase: quick-261203-qaq
plan: 01
subsystem: steam-library (update detection)
status: complete
tags: [steam, updates, gamelib-steamlib, ipc-contract, golden]
requires: []
provides:
  - "nullable `candidate` on steamlib_update_needs_pics / steamlib_update_observe (unreadable bridge ACF)"
  - "`PicsAt { Keep, Set, Clear }` on `updates::Decision`"
  - "golden/updates deltas.json with two named deltas and two-way guards"
affects: [update badge, getSteamUpdateInfo pull, sidecar mirror]
tech-stack:
  added: []
  patterns: ["golden delta derived from the recording by a stated rule (R, U), guarded both ways"]
key-files:
  created:
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/deltas.json
  modified:
    - src-tauri/crates/gamelib-steamlib/src/updates.rs
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
    - src-tauri/crates/gamelib-steamlib/tests/mirror.rs
    - src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/storeManagers/steam/updateDetection.ts
    - src/backend/storeManagers/steam/__tests__/updateDetection.test.ts
    - .planning/todos/completed/ (three todos moved from pending/)
decisions:
  - "A PICS time stands in the update cache only while the state's target is that PICS answer: pending-ACF and unreadable-ACF decisions answer PicsAt::Clear"
  - "A failed or timed-out PICS read with no prior state is unknown with its reason for registered games too; Steam running and branch-unresolved stay current from the ACF"
  - "candidate: null on the wire means a bridge bottle holds the app and its ACF did not read; the crate requires the key (Option::deserialize) so a missing candidate is refused like in zod"
metrics:
  duration: "~75 min"
  completed: 2026-12-03
commits: 7
plan_head_before: fc685f74fdbe7895e8ea40771d33f0ed46573936
plan_head_after: 449e0d09a325fa445d8943e1cc989b6d53665b08
actuals:
  tokens: 27000
  tasks: 3
  commits: 7
---

# Quick 261203-qaq: Steam update check — three updates.rs/updateDetection fixes Summary

An unreadable bridge ACF is now observed with `candidate: null` and decided `unknown`/`acf-unreadable` instead of being dropped. A registered game with no prior state and a failed PICS read is now `unknown` with the failure's reason, not `current`. A pending-ACF decision clears the app's PICS time, so the ACF's target is never reused as a PICS answer. Golden/updates has two named deltas, guarded in both directions.

## Commits

| Task | Kind | Hash | Message |
|------|------|------|---------|
| 1 | RED | 29e5acacb | test: an unreadable bridge ACF is dropped from the update check (RED) |
| 1 | fix | 125d0004a | fix: an unreadable bridge ACF is reported unknown instead of dropped |
| 2 | RED | a5ccd7d21 | test: a registered game with no prior and a failed PICS read is not current (RED) |
| 2 | fix | 84e9cf57e | fix: a failed PICS read never makes a registered game current on its own |
| 3 | RED | 3e393f1f0 | test: a pending pass leaves an old PICS time beside the ACF's target (RED) |
| 3 | fix | 4159f95ea | fix: a pending update clears the app's PICS time |
| 3 | docs | 449e0d09a | docs: close the three Steam update-check todos |

## Baselines and RED evidence

- Step 0 (HEAD fc685f74f, Windows): `cargo test -j 2 -p gamelib-steamlib --no-fail-fast` passed 158 tests with 0 failed across 18 targets (lib 34, dispatch 19, golden_updates 1 with `compared 45 floor 45`, `decisions replayed 64`). The 4 jest suites passed 291 tests.
- Task 1 TS RED: case 1 failed with `Expected length: 1, Received length: 0` (no observation for 101). Case 2 failed because the observations held `[['102','answer']]` only.
- Task 1 Rust tests 3–6 have no runtime RED. At HEAD they cannot compile: `candidate: None` is a type mismatch against `AcfUpdateFields`, `PicsAt` does not resolve, and the wire rejected `candidate: null`. I worked this out from the code and did not compile it against HEAD.
- Task 2 unit RED: `registered_with_no_prior_and_a_failed_pics_read_is_unknown_with_the_reason` failed with left `Current`, right `Unknown`. Golden RED: `updates--registered-pics-failure-no-prior-acf-current step 0: the decided states` showed recorded `current` against expected `unknown`/`pics-failed`. `updates--bridge-acf-unreadable-no-candidate` already passed on Task 1's owner, which is the expected result.
- Task 3 RED: `registered_with_an_update_pending_is_stale_from_the_acf_alone` failed with `Keep` vs `Clear`. The new unit test and `a_pending_pass_between_two_pics_answers_asks_pics_again` both failed with the PICS time still `Some(1795953600000)` (T0).

## Final results

- `cargo test -j 2 -p gamelib-steamlib --no-fail-fast`: 166 passed, 0 failed (158 + 8 new). Lib 39, dispatch 20, golden_updates 3 with `compared 45 floor 45` and `decisions replayed 65`.
- `cargo fmt -p gamelib-steamlib --check` passes. `cargo +1.99.1 clippy -p gamelib-steamlib --all-targets` gives no warning for any touched file.
- `cargo test -j 2 --bin gamelib-shell steamlib_dispatch`: 7 passed, so the regenerated contract compiles.
- jest (updateDetection, updateDetection.exit, updateShims, rustInvokeSchemas): 4 suites, 293 passed, 0 failed.
- `npx prettier --check` and `npx eslint` on the four TS paths pass. `pnpm -s codecheck` and `pnpm -s check:ipc-contract` exit 0.
- `golden/updates` against bf5727991: only `deltas.json` changed. `package.json`, `pnpm-lock.yaml` and `Cargo.lock` are unchanged.
- `pnpm -s planning-gates`: 12/12 passed.
- Delta guards were mutation-checked: I removed the bridge entry and named `updates--ttl-reuse-registered` instead. Both tests failed (the exact-set test, and "differs exactly when deltas.json names the case" for the unnamed differing case). I then restored the file byte for byte.

## Deviations from Plan

### Auto-fixed / added

**1. [Rule 2 - Missing validation] A missing `candidate` key is refused in the crate**
- **Found during:** Task 1
- **Issue:** serde treats a missing `Option<T>` field as `None`, so the crate's `UpdateObserveArgs` would have taken an observation with no `candidate` key as an unreadable ACF. zod refuses it. The generated shell struct is plain `Option<..>`, which is generator output and must not be hand-edited.
- **Fix:** `#[serde(deserialize_with = "Option::deserialize")]` on the crate's `candidate` makes the key required. `tests/dispatch.rs` now checks that both a string candidate and a missing candidate are refused on both update channels.
- **Commit:** 125d0004a

**2. [Cleanup] `Candidate.branch` removed from `updateDetection.ts`**
- Nothing read it, and it has no meaning for a null `fields`. `Candidate` is now `{ appId, kind, fields: AcfUpdateFields | null }`.

**3. Golden rule R also requires that the TS asked PICS about the app**
- `pics_of` gives every candidate of a failed pass the failure outcome, including apps that were never asked. Rule R therefore also requires that the app was in `pics.requested`, or that the step was a no-client case. Without this, a registered app with Steam running in a pass where only a bridge app failed would wrongly be expected `unknown`. No recorded case hits this today; the condition is in the rule's doc comment.

**4. `pnpm gen:ipc-contract` also printed `wrote src/common/types/ipc/ipcSchemaSnapshot.json`**
- That file's content did not change: `git status` showed no modification and `check:ipc-contract` reports it up to date. Only `ipc_contract.rs` changed.

No existing TS test pinned the old drop. `skips installs that are neither bridge nor native-registered` still passes unchanged.

## Consequence recorded (not changed)

An unreadable bridge app now has a cached `unknown`/`acf-unreadable`. `getSteamUpdateInfo` reads it, without re-detecting the bridge app, until the next library detection pass.

## Threat Flags

None. No new endpoint or channel is added. `candidate` admits only the strict object or `null`, checked by zod, the generated `from_args`, and the crate (`deny_unknown_fields`, a required key, and `bounded` on every `Some`).

## Owed, not run

- A live update pass on any OS for each of the three cases: a bridge app with an unreadable ACF, a registered game with Steam closed and PICS unreachable, and a pending update that clears inside ten minutes.
## graphify

`graphify update .` exited 0 and rebuilt the graph to 49146 nodes, 138782 edges and 1358 communities. `graphify-out/` is not tracked, so nothing was committed.

## Self-Check: PASSED

- All 7 commits exist on main (fc685f74f..449e0d09a).
- `deltas.json` exists, and the three todos are in `.planning/todos/completed/` with `## Resolution (2026-12-03)`.
