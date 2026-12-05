---
phase: quick-261203-qaq
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/updates.rs
  - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
  - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs
  - src-tauri/crates/gamelib-steamlib/tests/mirror.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/deltas.json
  - src-tauri/src/ipc_contract.rs
  - src/common/types/ipc/rustInvoke.ts
  - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
  - src/backend/storeManagers/steam/updateDetection.ts
  - src/backend/storeManagers/steam/__tests__/updateDetection.test.ts
  - .planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md
  - .planning/todos/completed/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md
  - .planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md
  - .planning/todos/completed/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md
  - .planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md
  - .planning/todos/completed/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md
files_deleted:
  - .planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md
  - .planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md
  - .planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md
autonomous: true
requirements: ["quick:261203-qaq"]

must_haves:
  truths:
    - "A bridge app whose bridge bottle holds it but whose ACF does not read is sent to the owner as one observation with `candidate: null` and `pics: { outcome: 'notAsked' }`. It is not named in the PICS call. The owner decides `unknown` with reason `acf-unreadable`, with no target, no pending counters and no estimate, and `checkedAt` set to the pass clock. `detectSteamUpdates` returns that state and the mirror holds it. At HEAD the app is dropped: no observation, no result, no cache entry"
    - "A Steam-registered game with no prior state whose PICS read failed or timed out is decided `unknown` with reason `pics-failed` or `pics-timeout`. At HEAD it is `current` with no reason. A registered game with Steam running, or whose branch PICS could not resolve, is still `current` from its ACF. A registered game with a prior state still keeps it, reaches its known target, or fixes its build, exactly as before"
    - "Storing a pending-ACF decision, or an unreadable-ACF decision, removes the app's PICS time. The next pass that is not pending, with Steam not running, asks PICS again (`needs_pics` is true) and takes the new answer's build. It never reuses the ACF's `TargetBuildID` as if PICS had said it"
    - "All 45 recorded `golden/updates` cases and `MANIFEST.json` (count 45, floor 45) are byte-identical to HEAD. A new `golden/updates/deltas.json` names exactly `updates--registered-pics-failure-no-prior-acf-current` and `updates--bridge-acf-unreadable-no-candidate`. The replay fails if a named case stops differing from its recording, and also if an unnamed case differs"
    - "A replay test runs pending between two PICS answers for one app. It is built from three recorded observations and fails at HEAD"
    - "The three todos are in `.planning/todos/completed/`, each with a `## Resolution (2026-12-03)` section, and `pnpm planning-gates` passes"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlib/src/updates.rs
      provides: "`UpdateObservation.candidate: Option<AcfUpdateFields>`, the three-way `PicsAt` on `Decision`, the unreadable-ACF arm, the registered no-prior failure arm, the pending arm clearing the PICS time"
      contains: "AcfUnreadable"
    - path: src/backend/storeManagers/steam/updateDetection.ts
      provides: "`classify` keeps an unreadable bridge app as a candidate, and the pass sends it with a null candidate and asks no PICS for it"
      contains: "candidate: null"
    - path: src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/deltas.json
      provides: "The two recorded cases the owner now deliberately decides differently, each with its reason"
      contains: "updates--bridge-acf-unreadable-no-candidate"
    - path: src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs
      provides: "The delta-aware replay with its guards, and the composed pending-between-two-answers test"
      contains: "delta_ids(\"updates\")"
  key_links:
    - from: src/backend/storeManagers/steam/updateDetection.ts
      to: src/common/types/ipc/rustInvoke.ts
      via: "the observation type is `RustInvokeArgsOf<RUST_STEAMLIB_UPDATE_OBSERVE>`, so `candidate: null` type-checks only once `steamlibObservation.candidate` is nullable"
      pattern: "nullable\\(\\)"
    - from: src/common/types/ipc/rustInvoke.ts
      to: src-tauri/src/ipc_contract.rs
      via: "`pnpm gen:ipc-contract` regenerates `SteamlibUpdateObserveArgs` and `SteamlibUpdateNeedsPicsArgs`, and the shell validates every call with `from_args` before the crate sees it; `pnpm check:ipc-contract` in CI fails on drift"
      pattern: "SteamlibUpdateObserveArgs"
    - from: src-tauri/crates/gamelib-steamlib/src/dispatch.rs
      to: src-tauri/crates/gamelib-steamlib/src/updates.rs
      via: "`observation()` maps the wire `candidate` (object or null) onto `UpdateObservation.candidate`"
      pattern: "candidate: Option<AcfUpdateFields>"
    - from: src-tauri/crates/gamelib-steamlib/src/updates.rs
      to: "UpdateCache::set"
      via: "`PicsAt::Clear` removes the app's PICS time, so `reusable_target` finds none on the next pass"
      pattern: "PicsAt::Clear"
---

<objective>
Close the three update-check todos together. Each one is a TS quirk that `updates::decide` copied branch for branch under
D-20, and each was filed instead of fixed:

- (a) `2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target` (minor). A pending-ACF decision
  stores the ACF's `TargetBuildID` and leaves an older PICS time beside it. Inside the 10-minute TTL the next pass that is not
  pending reuses that target as if PICS had returned it.
- (b) `2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read` (minor). A registered
  game with no prior state and a failed PICS read is cached as `current` with no reason.
- (c) `2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable` (minor). `classify` says an unreadable
  bridge ACF "is reported as unknown by the caller", but the caller drops the app.

Purpose: the update badge must never claim "up to date" or reuse a build that PICS did not say, and an app the check could
not read must show up as unknown instead of vanishing.
Output: the owner's decision and cache fixed in `updates.rs`; the nullable `candidate` on the wire (zod, the generated
contract, the crate's dispatch); the TS sender; the golden deltas with their guards and the composed pending test; the
three todos moved to `completed/`.

## Directions chosen

| Todo | Fix chosen | Why not the alternative |
|---|---|---|
| (a) | `Decision.pics_at` becomes a three-way `PicsAt { Keep, Set(u64), Clear }`. The pending arm answers `Clear`, and `UpdateCache::set` removes the time | The todo also offers "store the target's source beside it". A second field would need every reader of `target_build` to check it. The PICS time already *is* the source marker: a time stands in the cache only while the state's target is that PICS answer |
| (b) | With no prior state and `pics_failed` (a `pics-failed` or `pics-timeout` failure, the set the bridge arm already uses), a registered app is `unknown` with the failure's reason | Steam running (PICS not asked) and `branch-unresolved` (PICS answered, branch unreadable) are not failed reads. They stay `current` from the ACF, outside the todo |
| (c) | `candidate` becomes nullable on the wire. `null` means "a bridge bottle holds the app and its ACF did not read". The owner decides `unknown`/`acf-unreadable` | The todo also offers "drop the claim from the comment". The batch item rules that out: the app must be reported. A separate channel would add a constant, an allowlist entry and a shim for one bit of information |

The decided state for an unreadable ACF is as follows. State `unknown`, reason `acf-unreadable`, `kind` from the
observation. `installedBuild` and `branch` are carried from the prior state when the owner holds one; otherwise `""` and
`public` (the reply schema `steamUpdateState` already admits both, and `'acf-unreadable'` has been in its reason enum
since 74-04 without a producer). No `targetBuild`, no `pending`, no `estimate`; `checkedAt` is the pass clock. The decision
answers `PicsAt::Clear`, because it replaces the prior state with one PICS did not produce, which is the same pairing (a)
removes. `needs_pics` answers false for it, and the TS does not ask.

## What the todos and the item say that is not quite right

- "add a golden case" / "Record a golden case first". The updates oracle (`steamLibUpdates.oracle.test.ts`) was deleted
  in 89-19 (`7103731a8`), so no case can be recorded again. Under the precedent of quick tasks 261203-chz, -chy and -nwy,
  the 45 recorded cases and `MANIFEST.json` stay byte for byte as recorded. A changed expectation is a named entry in
  `golden/updates/deltas.json`, derived from the recording by a stated rule.
  - (c)'s case already exists: `updates--bridge-acf-unreadable-no-candidate` (89-06).
  - (b)'s case already exists: `updates--registered-pics-failure-no-prior-acf-current`.
  - (a) has no recorded case, and (a) changes none. Every recorded pending pass (`acf-pending-*`) has no earlier PICS time,
    so clearing one is a no-op there. The "pending between two PICS answers" run is a replay test in `golden_updates.rs`
    composed from three recorded observations, in the manner of `golden_reconcile`'s
    `boot_is_the_surface_then_the_diff_the_goldens_compose`.
- (c) concerns the bridge read only. `updates--acf-read-unavailable-no-candidate` is the native read answering nothing.
  That means no Steam-registered install was found, not that a known install's manifest is unreadable. It still sends no
  observation and is not a delta.
- Consequence to record, not to change: an unreadable bridge app now has a cached `unknown`. `getSteamUpdateInfo` reads
  it, without re-detecting a bridge app, until the next library detection pass. Before this fix the pull found no state, or
  an old one with its old `checkedAt`, which is the defect the todo names.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md
@.planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md
@.planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md
@src-tauri/crates/gamelib-steamlib/src/updates.rs
@src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs
@src/backend/storeManagers/steam/updateDetection.ts

<interfaces>
Rust owner (`gamelib-steamlib/src/updates.rs`, HEAD `bf5727991`):
- `pub struct UpdateObservation { app_id: String, kind: UpdateKind, candidate: AcfUpdateFields, pics: PicsInput, steam_not_running: bool, force: bool, now_ms: u64 }`. `candidate` becomes `Option<AcfUpdateFields>`
- `pub struct Decision { state: UpdateState, pics_at: Option<u64> }`, where `None` means keep. This becomes `pics_at: PicsAt` with `pub enum PicsAt { Keep, Set(u64), Clear }`
- `pub fn decide(prior: Option<&UpdateState>, prior_pics_at: Option<u64>, obs: &UpdateObservation, ttl_ms: u64) -> Decision`
- `pub fn needs_pics(prior, prior_pics_at, obs, ttl_ms) -> bool`; private `wants_pics(obs)`, `reusable_target(..)`, `branch_of(&AcfUpdateFields)`
- `UpdateCache::set(&mut self, d: Decision) -> bool` returns whether the cache changed, and `Owner::update_observe` bumps `rev` and pushes a frame only then
- `UpdateReason::AcfUnreadable` exists, serialises `acf-unreadable`, and has no producer at HEAD
- `Owner::update_needs_pics(&obs)`, `Owner::update_observe(&obs) -> UpdateReply`, `Owner::update_state(id)`, `Owner::update_pics_at(id)`

Crate dispatch (`gamelib-steamlib/src/dispatch.rs`): `struct UpdateObserveArgs { app_id, kind, candidate: AcfUpdateFields, pics: WirePics, steam_not_running, force, now_ms }` with `deny_unknown_fields`; `fn observation(op, a) -> Result<UpdateObservation, String>` runs `bounded` over `steamapps_dir`, `buildid`, `target_build_id` and `beta_key`.

Wire (TS): `steamlibObservation` in `src/common/types/ipc/rustInvoke.ts` (line 323) is shared by `RUST_STEAMLIB_UPDATE_NEEDS_PICS` and `RUST_STEAMLIB_UPDATE_OBSERVE`. `SteamUpdateObservation = RustInvokeArgsOf<typeof RUST_STEAMLIB_UPDATE_OBSERVE>[0]` (`mirror/updateShims.ts`). The shell validates with the generated `SteamlibUpdateObserveArgs::from_args` (`src-tauri/src/steamlib_dispatch.rs:100`) before the crate's own `dispatch`. `meta/genIpcContract.ts` turns a nullable object into `Option<..>` (its line 206).

TS sender (`updateDetection.ts`): `classify(deps, appId): Promise<Candidate | null>`, where `Candidate = { appId, kind, fields: AcfUpdateFields, branch }`; `observationOf(c, pass)`; the pass asks `steamlibUpdateNeedsPics` per candidate, makes one batched `getProductInfo` for `needPics`, then awaits `steamlibUpdateObserve` per candidate in order.

Golden helpers (`tests/common/mod.rs`): `slice_cases(slice)` skips `MANIFEST`, `deltas` and `cases`; `delta_ids(slice) -> BTreeSet<String>` returns an empty set when there is no `deltas.json`; `golden_dir(slice)`, `parse_file`. A `deltas.json` is an object of case id to reason, tab-indented, with a trailing newline (see `golden/session/deltas.json`). Each recorded detect step holds `observe` (`candidates`, `pics.outcome` in `not-asked|answer|failure|timeout`, `pics.requested`, `pics.builds`, `nowMs`, `force`, `steamNotRunning`), `results`, `cacheBefore`/`cacheAfter`, `picsAtBefore`/`picsAtAfter`, and `rust`: the TS's ACF read calls in the order `classify` made them, each with `channel`, `args[0].appId` and `reply`. Exactly one recorded call has a null `steampoll_acf_read_update_from_dir` reply: `updates--bridge-acf-unreadable-no-candidate` step 0, app 2001 (measured 2026-12-03).
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An unreadable bridge ACF reaches the owner and is decided unknown, end to end</name>
  <files>src/backend/storeManagers/steam/updateDetection.ts, src/backend/storeManagers/steam/__tests__/updateDetection.test.ts, src/common/types/ipc/rustInvoke.ts, src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts, src-tauri/src/ipc_contract.rs, src-tauri/crates/gamelib-steamlib/src/dispatch.rs, src-tauri/crates/gamelib-steamlib/src/updates.rs, src-tauri/crates/gamelib-steamlib/tests/dispatch.rs, src-tauri/crates/gamelib-steamlib/tests/mirror.rs, src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs</files>
  <read_first>
    - src/backend/storeManagers/steam/updateDetection.ts (all of it, 275 lines)
    - src/backend/storeManagers/steam/__tests__/updateDetection.test.ts lines 1 to 200 (the scripted owner, `staleAt`, `observed()`, `lib`, `addBridge`, and the bridge mock: ids starting with `1` resolve to bottle `b`)
    - src/common/types/ipc/rustInvoke.ts lines 318 to 352 (`steamlibObservation`)
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts lines 600 to 640 (the NEEDS_PICS and OBSERVE ok/bad samples)
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs lines 378 to 455 (`WirePics`, `UpdateObserveArgs`, `observation()`)
    - src-tauri/crates/gamelib-steamlib/src/updates.rs lines 95 to 445 (the observation, `Decision`, `wants_pics`, `needs_pics`, `decide`, `UpdateCache`)
    - src-tauri/crates/gamelib-steamlib/tests/dispatch.rs lines 70 to 120 and 525 to 550 (`observation()`, `valid_args`, `the_update_ops_decide_estimate_and_forget`)
  </read_first>
  <behavior>
    TS (`updateDetection.test.ts`, new cases in the `detectSteamUpdates` describe):
    - 1 (RED at HEAD). `lib('101')` with the bridge mock resolving `101` to bottle `b` and no `addBridge('101', ..)`. The owner is scripted to answer `{ appId: '101', kind: 'bridge', state: 'unknown', installedBuild: '', branch: 'public', reason: 'acf-unreadable', checkedAt }`. `observed()` is exactly one observation with `appId: '101'`, `kind: 'bridge'`, `candidate: null` and `pics: { outcome: 'notAsked' }`. `fake.callsOn(RUST_STEAMLIB_UPDATE_NEEDS_PICS)` holds no call for `101`, `getProductInfo` was not called, the pass returns that state, and `getLastKnownSteamUpdateState(deps, '101')` reads it.
    - 2 (RED at HEAD). A mixed pass: `101` unreadable and `102` a readable bridge app (`addBridge('102', '1')`), with the owner saying `102` needs PICS. The batched PICS call names `[102]` only. Observations go out in library order, `101` with `candidate: null` and `102` with its ACF fields and an `answer` outcome.
    - Existing cases keep passing. `skips installs that are neither bridge nor native-registered` (id `301`, no bottle and no native ACF) still sends nothing. If an existing case pinned the old drop of an unreadable bridge app, change its expectation and name it in the SUMMARY.
    Rust (`updates.rs` unit tests):
    - 3. With no prior state, an observation with `candidate: None` (kind bridge) decides `unknown`, reason `AcfUnreadable`, `installed_build` `""`, branch `public`, no target, no pending, no estimate, `checked_at` the pass clock, and `PicsAt::Clear`. `needs_pics` answers false for it, forced or not.
    - 4. With a prior `stale` 100 to 200 on branch `beta` carrying an estimate for 200 and a PICS time, the same observation decides `unknown`/`AcfUnreadable` with `installed_build` `"100"`, branch `beta`, no target and no estimate. Storing it through `UpdateCache::set` removes the PICS time and returns true.
    - 5. `UpdateCache::set` with `PicsAt::Clear` on an app that has no PICS time and an identical state returns false (no `rev` bump for nothing). Every existing assertion on `pics_at` keeps its meaning: `Some(t)` becomes `PicsAt::Set(t)` and `None` becomes `PicsAt::Keep`.
    Wire (`tests/dispatch.rs`, `rustInvokeSchemas.test.ts`):
    - 6. `steamlib_update_observe` with `"candidate": null` and `"kind": "bridge"` answers a state with `state` `unknown` and `reason` `acf-unreadable`. `steamlib_update_needs_pics` with it answers `{ needsPics: false }`. A `candidate` that is a string is refused as bad args.
    - 7. Both TS schemas accept `{ ...observation, candidate: null }`, and both refuse `candidate: 'x'` and an observation with `candidate` missing.
  </behavior>
  <action>
    Step 0, before any edit. From `src-tauri`, run `cargo test -j 2 -p gamelib-steamlib --no-fail-fast` and record passed/failed per target. From the repo root, run the jest command of this task's verify. Measured 2026-12-03 on this Windows host: 4 suites and 291 tests, all passing. Leave the working tree's unrelated uncommitted edits alone: `tests/boot_bounds.rs`, `tests/golden_write_sites.rs`, `steamLoginPollLifecycle.test.tsx` and the untracked `.planning/` paths are not this item's. Stage only this plan's paths, by name, in every commit.

    RED. Add TS cases 1 and 2 and run the suite. Both must fail at HEAD because no observation is sent for `101`; record the messages. Commit the TS tests alone: `test(quick-261203-qaq): an unreadable bridge ACF is dropped from the update check (RED)`.

    Wire (todo c). In `rustInvoke.ts`, make `steamlibObservation.candidate` nullable: the strict object, then `.nullable()`, kept required. Extend the comment above `steamlibObservation`: `null` is a bridge app whose bottle holds it and whose ACF did not read. Run `pnpm gen:ipc-contract`. Expect only `src-tauri/src/ipc_contract.rs` to change, with the `candidate` field of `SteamlibUpdateNeedsPicsArgs` and `SteamlibUpdateObserveArgs` becoming an `Option`. If the generator rewrites any other file, commit it as well and record it in the SUMMARY; never hand-edit the generated file. Add samples 7 to `rustInvokeSchemas.test.ts`, for both channels.

    Owner (todo c). In `updates.rs`:
    - Change `UpdateObservation.candidate` to `Option<AcfUpdateFields>` and document `None` as the TS wire `null`.
    - Replace `Decision.pics_at: Option<u64>` with `pub enum PicsAt { Keep, Set(u64), Clear }`, and rewrite each existing producer one for one (`Some(t)` to `Set(t)`, `None` to `Keep`). `UpdateCache::set` inserts on `Set`, removes on `Clear` (changed when a time was removed) and does nothing on `Keep`.
    - `wants_pics` is false for `None`.
    - `decide` returns first for `None` with the state described in this plan's objective, carrying `installed_build` and `branch` from the prior when there is one, and `PicsAt::Clear`. Write the reason in its doc comment: it replaces the prior with a state no PICS answer produced. It does not run the estimate carry-over, since there is no target.
    - Every other arm reads the candidate once through a local binding and is otherwise unchanged in this task.
    - Update the `decide` doc list with a new first item for the unreadable ACF, and the module header's description of the observation.

    In the crate's `dispatch.rs`, make `UpdateObserveArgs.candidate` an `Option<AcfUpdateFields>` and run the `bounded` checks only on `Some`. In `tests/mirror.rs` and `tests/golden_updates.rs`, wrap the decoded candidate in `Some(..)` and change nothing else (the golden translation is Task 2's). Add case 6 to `tests/dispatch.rs`, next to `the_update_ops_decide_estimate_and_forget`, and the string-candidate refusal next to the existing `long_build` refusal.

    Sender (todo c). In `updateDetection.ts`:
    - `classify` keeps a bridge app whose `readAcfUpdateFieldsFromDir` answers null as a candidate whose fields are null. Only the bridge branch may produce one; a native read that answers null still yields no candidate.
    - The `needsPics` round does not call `steamlibUpdateNeedsPics` for it (its answer is false) and keeps the index alignment of `asks`.
    - `observationOf` sends `candidate: null` for it, and the observe loop sends it with `pics: { outcome: 'notAsked' }` in candidate order.
    - Rewrite the comment in `classify` so it states what now happens: an unreadable bridge ACF is observed with no candidate and the owner reports it `unknown`/`acf-unreadable`.
    - In `updateDetection.test.ts`, make `staleAt` (and any other reader of `obs.candidate`) null-safe so `pnpm codecheck` passes.

    Keep the sidecar exit contract: no timer, handle or new boot work. The pass stays one batched PICS call bounded by `withTimeout`.

    Write the Rust tests 3 to 6 with the change. At HEAD they cannot compile, because the type cannot carry an unreadable ACF; record that compile error as their RED in the SUMMARY. Commit: `fix(quick-261203-qaq): an unreadable bridge ACF is reported unknown instead of dropped`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib && S=src/backend/storeManagers/steam && npx jest --selectProjects=Backend --runTestsByPath $S/__tests__/updateDetection.test.ts $S/__tests__/updateDetection.exit.test.ts $S/mirror/__tests__/updateShims.test.ts src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts   # EXPECT 4 suites, 0 failed, more than 291 passed (291 at step 0 plus the new cases)</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && S=src/backend/storeManagers/steam && npx prettier --check $S/updateDetection.ts $S/__tests__/updateDetection.test.ts src/common/types/ipc/rustInvoke.ts src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts && npx eslint $S/updateDetection.ts $S/__tests__/updateDetection.test.ts src/common/types/ipc/rustInvoke.ts src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts && pnpm -s codecheck && pnpm -s check:ipc-contract   # EXPECT exit 0. All four TS paths report "ignored": false under --file-info (measured 2026-12-03); ipc_contract.rs has no prettier parser and is held by check:ipc-contract instead</automated>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --lib updates:: && cargo test -j 2 -p gamelib-steamlib --test dispatch --test mirror --test golden_updates && cargo fmt -p gamelib-steamlib --check   # EXPECT 0 failed; golden_updates still compares 45 floor 45 with no translation change</automated>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlib --all-targets --message-format=short   # EXPECT no warning line naming updates.rs, dispatch.rs, tests/dispatch.rs, tests/mirror.rs or tests/golden_updates.rs</automated>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 --bin gamelib-shell steamlib_dispatch   # EXPECT 0 failed and the regenerated contract compiles. Slow to build: start it with run_in_background and wait for it</automated>
  </verify>
  <done>TS cases 1 and 2 were seen failing at HEAD and pass. An unreadable bridge app produces one `candidate: null` observation and an `unknown`/`acf-unreadable` result in the mirror. The wire accepts `null` at zod, the shell contract and the crate. `PicsAt` replaces `Option<u64>` with no change in meaning for any existing arm. Two commits, RED then fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A failed PICS read with no prior is unknown, and golden/updates replays its two deltas</name>
  <files>src-tauri/crates/gamelib-steamlib/src/updates.rs, src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/deltas.json</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs (all of it, 176 lines)
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs lines 195 to 250 (`slice_cases`, `manifest`, `delta_ids`)
    - src-tauri/crates/gamelib-steamlib/tests/golden_persist.rs lines 168 to 206 (the guards: every named id is a recorded case, every named case is replayed as a delta, a delta must differ)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/session/deltas.json (the file shape and the wording of a reason)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/updates--registered-pics-failure-no-prior-acf-current.json and updates--bridge-acf-unreadable-no-candidate.json
  </read_first>
  <behavior>
    - 1 (RED at HEAD, unit). In `updates.rs`, a registered observation with no prior and `PicsInput::Failed` decides `unknown` with `PicsFailed`, and with `PicsInput::Timeout` it decides `unknown` with `PicsTimeout`. Both have no target and `PicsAt::Keep`. A registered app with Steam running, and one whose answer leaves the branch unresolved (`answer(json!({}))`), are still `current` with no reason. Split the HEAD test `registered_with_steam_running_or_no_prior_is_current_from_the_acf` so its name stays true.
    - 2 (RED at HEAD, golden). The replay of `updates--registered-pics-failure-no-prior-acf-current` expects the recorded result and `cacheAfter` entry with `state: "unknown"` and `reason: "pics-failed"`, everything else as recorded. Against HEAD's `decide` it fails on the decided state.
    - 3 (golden). The replay of `updates--bridge-acf-unreadable-no-candidate` sends one unreadable observation for app 2001. It expects `update_needs_pics` false and one result `{ appId: "2001", kind: "bridge", state: "unknown", installedBuild: "", branch: "public", reason: "acf-unreadable", checkedAt: 1795953600000 }`, the same value as `cacheAfter["2001"]`, and `picsAtAfter["2001"]` null. It passes on Task 1's owner.
    - 4 (guards). `deltas.json` names exactly those two ids. Every named id is a recorded case. Each reason is longer than 100 characters. For every case, "the derived expectation differs from the recording in some step" holds exactly when the case is named. A named case that stops differing fails, and an unnamed case that differs fails.
    - 5. The other 43 cases replay exactly as before. The report still reads `compared 45 floor 45`, and the decisions replayed rise by one (the unreadable observation).
  </behavior>
  <action>
    Order of work: unit RED, then the golden RED, then the fix.

    Unit RED: write behaviour 1 in `updates.rs`'s tests, run `cargo test -p gamelib-steamlib --lib updates::` and record the failure.

    Golden. Create `deltas.json` with the two ids, in the session file's shape (tab indent, trailing newline). Each reason is in plain words and names quick 261203-qaq and its todo slug.
    - `updates--registered-pics-failure-no-prior-acf-current`: the TS, ported branch for branch (D-20), cached a registered game with no prior state and a failed PICS read as `current` with no reason. The owner now decides `unknown` with the failure's reason, as it already did for a bridge game. The recording still holds `current`, and the replay expects the recorded result and cache entry with state `unknown` and reason `pics-failed`.
    - `updates--bridge-acf-unreadable-no-candidate`: `classify` said an unreadable bridge ACF is reported as unknown by the caller, but the caller dropped the app. The sender now sends an observation with a null candidate and the owner decides `unknown`/`acf-unreadable`. The replay derives the observation from the recorded `steampoll_acf_read_update_from_dir` call that answered null, and expects one result and a cache entry for 2001, with no PICS time.
    Do not edit any recorded case or `MANIFEST.json`, and record nothing again: the oracle was deleted in 89-19.

    In `golden_updates.rs`, keep the replay one function, and make the translation and the expectation each a stated rule that applies to every case. The delta list is where a rule's effect is allowed to differ from the recording.
    - Translation (todo c). Build a detect step's observations by walking its `rust` ACF read calls in order. A call whose appId has a recorded candidate yields that candidate's observation. A `steampoll_acf_read_update_from_dir` call whose reply is not ACF fields (null, or a recorded rejection) yields an unreadable observation: kind bridge, `candidate: None`, `PicsInput::NotAsked`, and the step's clock, force and Steam probe. A native read that answered nothing yields nothing. An unreadable observation is expected to answer `update_needs_pics` false even when the step had no client.
    - Expectation rule R (todo b). A recorded result with kind `registered`, state `current`, no `reason` and no `targetBuild`, whose observation's PICS outcome is `failure` or `timeout` and whose app the owner held no state for before that observation, is expected as `unknown` with reason `pics-failed` or `pics-timeout`. The same applies to that app's `cacheAfter` entry.
    - Expectation rule U (todo c). Each unreadable observation's expected state is the one in behaviour 3, with `installedBuild` and `branch` from the owner's prior state when it held one. It is inserted into `results` at its observation's position, and it is the app's `cacheAfter` value; its `picsAtAfter` is null.
    - Compare the owner against the derived expectations (results, `cacheAfter`, `picsAtAfter`), and keep `cacheBefore`/`picsAtBefore` against the recording.
    - Add the guards in behaviour 4, in the manner of `golden_persist.rs`: a separate test such as `the_documented_deltas_are_exactly_those_this_replay_treats_differently`, or assertions inside the main test.
    - Update the module header: the deltas, the two rules, and that the oracle cannot record again.

    Run `--test golden_updates`. Record the failure of `updates--registered-pics-failure-no-prior-acf-current` (decided `current`, expected `unknown`) and that `updates--bridge-acf-unreadable-no-candidate` already passes. Commit the unit test, `deltas.json` and the replay: `test(quick-261203-qaq): a registered game with no prior and a failed PICS read is not current (RED)`.

    Fix (todo b). In `decide`, a failed read (`pics_failed`) with no prior is `unknown` with `fail` as the reason, for a registered app as for a bridge app. The registered arm with a prior is untouched, and the registered fallback to `current` stays for the cases where PICS was not asked or answered with an unresolved branch. Rewrite items 5 and 6 of the `decide` doc list to match. In `updateDetection.ts`'s header, nothing changes in this task: Task 3 rewrites that sentence together with its own. Commit: `fix(quick-261203-qaq): a failed PICS read never makes a registered game current on its own`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --lib updates:: && cargo test -j 2 -p gamelib-steamlib --test golden_updates -- --nocapture && cargo fmt -p gamelib-steamlib --check   # EXPECT 0 failed; the report reads "compared 45 floor 45" and the decisions replayed are one more than in Task 1's run. deltas.json is prettier-ignored ("ignored": true, measured 2026-12-03) and prettier has no Rust parser, so cargo fmt is this task's formatter check</automated>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlib --all-targets --message-format=short   # EXPECT no warning line naming updates.rs or tests/golden_updates.rs</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && G=src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates && git add -N $G/deltas.json && test "$(git diff --name-only bf5727991 -- $G)" = "$G/deltas.json"   # EXPECT exit 0: no recorded case and no MANIFEST.json changed</automated>
  </verify>
  <done>Behaviour 1 and the golden RED were seen failing and now pass. `deltas.json` names exactly the two cases, and the guards fail on a named delta that stops differing and on an unnamed case that differs. 45 cases are compared. Two commits, RED then fix.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: A pending decision drops the old PICS time, the pending-between-two-answers replay pins it, and the todos close</name>
  <files>src-tauri/crates/gamelib-steamlib/src/updates.rs, src-tauri/crates/gamelib-steamlib/tests/golden_updates.rs, src/backend/storeManagers/steam/updateDetection.ts, .planning/todos/pending/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md, .planning/todos/completed/2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target.md, .planning/todos/pending/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md, .planning/todos/completed/2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read.md, .planning/todos/pending/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md, .planning/todos/completed/2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable.md</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/src/updates.rs, the pending arm of `decide` and the tests `registered_with_an_update_pending_is_stale_from_the_acf_alone` and `the_cache_only_ever_holds_what_decide_gave_it` (as Tasks 1 and 2 left them)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates/updates--registered-stale-build.json, updates--acf-pending-target-differs.json and updates--ttl-reuse-registered.json (the three recorded observations the composed test uses)
    - .planning/todos/completed/2026-12-02-steam-redeem-not-connected-hides-the-refusal-cause.md from its `## Resolution (2026-12-03)` heading to the end (the form of a resolution section)
  </read_first>
  <behavior>
    - 1 (RED at HEAD, unit). `registered_with_an_update_pending_is_stale_from_the_acf_alone` asserts `PicsAt::Clear`, with the message that the ACF's target is not a PICS answer, so no PICS time may stand beside it.
    - 2 (RED at HEAD, unit). The cache holds a PICS answer at T0 for app 1000 (stale 100 to 200). Storing the pending decision (target 300, at T0 + 500) returns true and leaves `pics_fetched_at("1000")` as `None`. Then a non-pending registered observation at T0 + 1000 with Steam not running gets `needs_pics` true. At HEAD the time stays T0, `needs_pics` is false, and `decide` reuses 300.
    - 3 (RED at HEAD, golden). New test `a_pending_pass_between_two_pics_answers_asks_pics_again` in `golden_updates.rs`, driving one `Owner` from `Fixture`, with observations decoded by the existing helpers from the recordings:
      - Pass 1: `updates--registered-stale-build` step 0 at its recorded clock. The decided state and PICS time equal that case's recorded `cacheAfter`/`picsAtAfter` (stale to 200, time T0).
      - Pass 2: `updates--acf-pending-target-differs` step 0, re-timed to T0 + 500. The state is stale to 300 with its pending counters, and `update_pics_at("1000")` is `None`.
      - Pass 3: `updates--ttl-reuse-registered` step 1 at its recorded T0 + 1000. `update_needs_pics` is true, and its PICS input is `updates--registered-stale-build`'s recorded answer. The decided target is `200` (the answer), not `300` (the ACF's target), with no pending counters and PICS time T0 + 1000.
    - 4. All of `golden/updates` (45 cases, the two deltas) and every other test in the crate still pass.
  </behavior>
  <action>
    RED: write behaviours 1, 2 and 3, run `--lib updates::` and `--test golden_updates`, and record the failures. Commit: `test(quick-261203-qaq): a pending pass leaves an old PICS time beside the ACF's target (RED)`.

    Fix (todo a). In `decide`, the pending arm (a registered app whose ACF says an update is pending) answers `PicsAt::Clear` instead of `Keep`. Rewrite item 1 of the `decide` doc list: the target is the ACF's, so the app's PICS time is cleared, and the next pass that is not pending asks PICS again instead of reusing a build PICS never said. Update `Decision`'s doc for `PicsAt`, keeping the rule that a time stands in the cache only while the state's target is that PICS answer.

    In `updateDetection.ts`, rewrite the header sentence "with no prior knowledge a registered game falls back to its ACF". With no prior knowledge, a failed PICS read leaves the game `unknown` with its reason (Task 2), and a bridge app whose ACF cannot be read is `unknown`/`acf-unreadable` (Task 1). Match the file's own width, about 120 columns.

    Commit: `fix(quick-261203-qaq): a pending update clears the app's PICS time`.

    Close the todos. `git mv` each of the three from `.planning/todos/pending/` to `.planning/todos/completed/` with the same file name, frontmatter and body unchanged, and append a `## Resolution (2026-12-03)` section to each. Use plain sentences and say only what was run: the quick id, the RED and fix commit hashes, what changed, the golden evidence and the counts.
    - (a): `PicsAt::Clear` on the pending arm, and that the composed replay is the golden pending-between-two-answers run, because the oracle cannot record and no recorded case moved.
    - (b): failure and timeout both, with Steam running and branch-unresolved left `current`, and the delta.
    - (c): the nullable `candidate` on the wire, the decided state, and the delta. Say where the todo was not exact: the golden case already existed.
    Each section also says what is owed and was not run: a live app pass on any OS.

    Commit the three moves: `docs(quick-261203-qaq): close the three Steam update-check todos`. Then run `graphify update .` (CLAUDE.md, after code changes) and report its result. Do not push, and do not write STATE.md, ROADMAP.md or BATCH.json.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --no-fail-fast && cargo fmt -p gamelib-steamlib --check   # EXPECT 0 failed, or exactly the failures recorded at Task 1 step 0 (the working tree carries another item's uncommitted test edits); passed = step 0 plus every test this plan added</automated>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlib --all-targets --message-format=short   # EXPECT no warning line naming updates.rs or tests/golden_updates.rs</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && S=src/backend/storeManagers/steam && npx prettier --check $S/updateDetection.ts && npx eslint $S/updateDetection.ts && npx jest --selectProjects=Backend --runTestsByPath $S/__tests__/updateDetection.test.ts $S/__tests__/updateDetection.exit.test.ts   # EXPECT exit 0 and 0 failed (updateDetection.ts reports "ignored": false under --file-info; the todo files are under .planning and prettier-ignored)</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && for t in 2026-11-29-steam-update-cache-keeps-an-old-pics-time-over-an-acf-derived-target 2026-11-29-steam-update-check-caches-current-for-a-registered-game-after-a-failed-pics-read 2026-11-29-steam-update-check-drops-an-app-whose-bridge-acf-is-unreadable; do test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" || { echo "not closed: $t"; exit 1; }; done   # EXPECT exit 0 and no output</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && G=src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/updates && test "$(git diff --name-only bf5727991 HEAD -- $G)" = "$G/deltas.json" && git diff --quiet bf5727991 HEAD -- package.json pnpm-lock.yaml src-tauri/Cargo.lock   # EXPECT exit 0: only deltas.json moved under golden/updates, and nothing was installed</automated>
    <automated>cd /c/Users/grays/Projects/GameLib && pnpm -s planning-gates   # EXPECT every gate passed; run with a 300000 ms timeout</automated>
  </verify>
  <done>Behaviours 1 to 3 were seen failing and pass. The whole crate is green against its step 0 baseline. The three todos are in `completed/` with resolution sections, the planning gates pass, and `graphify update .` ran. Three commits: RED, fix, docs.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| sidecar to shell (`rustInvoke`) | `steamlib_update_needs_pics` and `steamlib_update_observe` arguments built by the TS sender cross into the Rust shell and then the `gamelib-steamlib` owner |
| owner to renderer (mirror frame, reply) | the decided `SteamUpdateState` reaches the sidecar mirror and the update badge's pull |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261203-qaq-01 | Tampering | `candidate` on the two update channels | low | mitigate | `candidate` admits only the existing strict object or `null`, checked three times: zod `steamlibObservation` at the sender, the generated `SteamlibUpdate*Args::from_args` in the shell, and `deny_unknown_fields` plus `bounded` in the crate's `observation()`, run on every `Some`. A string candidate is refused (Task 1 behaviours 6 and 7) |
| T-261203-qaq-02 | Spoofing / integrity | the update badge | low | accept | A `null` candidate can only make one app `unknown` until its next pass. The owner's decision from it holds no wire text but the numeric-checked appId and the prior's own fields, and never produces `stale` or `current`. A failed PICS read can no longer produce `current` either (Task 2) |
| T-261203-qaq-03 | Information disclosure | logs | low | accept | No log line is added. The pass summary logs counts only, and no path, build or branch text reaches a log |
| T-261203-qaq-04 | Denial of service | sidecar exit (stdin EOF) | low | mitigate | No timer, watcher or boot work is added. An unreadable app costs one more `steamlibUpdateObserve` call inside the existing pass, and no PICS or needs-PICS call |
| T-261203-qaq-SC | Tampering | npm/pip/cargo installs | high | mitigate | Nothing is installed. Task 3's verify asserts `package.json`, `pnpm-lock.yaml` and `src-tauri/Cargo.lock` are unchanged from `bf5727991` |
</threat_model>

<verification>
- `cargo test -j 2 -p gamelib-steamlib --no-fail-fast` from `src-tauri`: green against the Task 1 step 0 baseline, with `golden updates: compared 45 floor 45`.
- `cargo test -j 2 --bin gamelib-shell steamlib_dispatch` and `pnpm check:ipc-contract`: the regenerated contract compiles and matches its generator.
- The jest command of Task 1 (4 suites) and `pnpm codecheck`: green.
- `golden/updates`: only `deltas.json` is new; the 45 recorded cases and `MANIFEST.json` are unchanged from `bf5727991`.
- `pnpm planning-gates`: every gate passes once the three todos are in `completed/`.
</verification>

<success_criteria>
- (c) An unreadable bridge ACF yields an `unknown`/`acf-unreadable` state in the mirror instead of no state, and the comment in `classify` is true.
- (b) A registered game with no prior and a failed or timed-out PICS read is `unknown` with its reason, never `current`.
- (a) A pending-ACF decision removes the app's PICS time. The composed replay proves the next non-pending pass asks PICS and takes its answer.
- Golden expectations differ from the recordings only for the two named deltas, and the replay enforces that in both directions.
- The three todos are closed with resolution sections.
</success_criteria>

<output>
Create `.planning/quick/261203-qaq-steam-update-check-fix-the-three-updates-rs-updatedetection/261203-qaq-SUMMARY.md` when done
</output>
