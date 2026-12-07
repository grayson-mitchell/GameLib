---
phase: quick-261204-nnh
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json
  - .planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
  - .planning/todos/completed/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
autonomous: true
requirements: ["quick:261204-nnh"]

must_haves:
  truths:
    - "When the library owner refuses a Steam Refresh's apply, `steam_metadata` stays exactly as it was before the apply. The Refresh still emits `syncing` then `failed`/`sync-failed`, rejects with the owner's text and releases its lease, all as recorded"
    - "When the apply succeeds, the Refresh writes the same `steam_metadata` entries as before, under the same compare-and-set. It writes them after the library apply and before the after-refresh reconcile, so the reconcile still reads the Refresh's metadata"
    - "All 42 `golden/refresh` recordings and `MANIFEST.json` stay byte for byte as recorded. `refresh--apply-throws-sync-failed` is named in a new `refresh/deltas.json`. The replay derives its expectation from the recording by one rule, and a guard test proves the rule changes that case and no other"
    - "The TypeScript original is not a live path: `rustRefresh.ts` was deleted in 90-18 (`7fcd36862`) and nothing in `src/` or `meta/` imports it, so there is no TypeScript parity to keep"
    - "The todo is in `.planning/todos/completed/` with a Resolution that says what ran and what is owed"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/refresh.rs"
      provides: "`Run::apply_result` in the order library apply, then metadata, then reconcile, with the order and its reasons in the doc comment"
      contains: "261204-nnh"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs"
      provides: "the refused-apply rule, the delta table, the guard test, and the order test that reads the metadata at each owner call"
      contains: "refused_apply_metadata"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json"
      provides: "the documented difference from the recorded TypeScript for the one case the new order changes"
      contains: "refresh--apply-throws-sync-failed"
    - path: ".planning/todos/completed/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md"
      provides: "the closed todo with its Resolution"
      contains: "## Resolution (2026-12-04)"
  key_links:
    - from: "Run::apply_result (refresh.rs)"
      to: "OwnerPort::apply_refresh, then apply_metadata_updates, then Run::reconcile(AfterRefresh)"
      via: "the `?` on the owner's reply returns before any metadata write"
      pattern: "apply_refresh\\("
    - from: "replay (golden_refresh.rs)"
      to: "refresh/deltas.json"
      via: "refused_apply_metadata picks the expected metadata file; the guard test pins deltas.json's keys to the cases the rule changes"
      pattern: "REFUSED_APPLY_DELTAS"
    - from: "ScriptedOwner::take (golden_refresh.rs)"
      to: "snapshot_metadata (refresh_inputs.rs)"
      via: "a copy of the metadata store taken at each owner call, which the order test reads"
      pattern: "snapshot_metadata"
---

<objective>
Fix the todo `.planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md`.
`Run::apply_result` in `gamelib-steamsvc/src/refresh.rs` writes the Refresh's `steam_metadata` updates first and the
library second. So when the owner refuses the apply, the Refresh reports `sync-failed`, but the metadata has already
changed while the library has not. After this plan, the order is: the library through the owner first, then the
`steam_metadata` updates, then the after-refresh reconcile. A refused apply then leaves `steam_metadata` unchanged.
The one recording that captured the old order, `refresh--apply-throws-sync-failed`, is replayed as a documented
delta. The recording itself is not edited.

Purpose: one Refresh leaves the library and its metadata cache in step. The todo names a "library apply first" fix and
a "roll back on refusal" fix. This plan uses the first, because the compare-and-set `apply_metadata_updates` already
makes the second order safe, as the todo says.

Output: the reordered `apply_result` and its doc comments, two new tests in `golden_refresh.rs` plus the delta rule,
`refresh/deltas.json`, and the todo moved to `completed/` with a Resolution.

Decisions this plan makes (no CONTEXT.md exists for a quick item; each is chosen here and justified):
- Q-01 The metadata write goes between the library apply and the reconcile, never after the reconcile. The
  after-refresh reconcile reads `steam_metadata`: `Owner::is_bridge_authoritative` calls `metadata_entry` from inside
  the reconcile loop (`gamelib-steamlib/src/reconcile.rs`, the call near line 489). Today that read sees the
  Refresh's metadata, and it must keep doing so. The owner's `apply_refresh` reads no `steam_metadata`
  (`gamelib-steamlib/src/refresh.rs` takes only the entries and the time), so moving the write after it changes no
  input of the apply.
- Q-02 The TypeScript original is not a live path, so there is no parity work. `rustRefresh.ts` and its tests were
  deleted in 90-18 (`7fcd36862`). `steamSvcRefresh.oracle.test.ts` was retired in 90-17 and keeps only the manifest,
  the floor and the folder in step. The recording is the TypeScript's only record, so the delta file records the
  divergence.
- Q-03 The recording is never edited. The house pattern (quicks 261203-7fy, 261203-qas and 261203-nwy, and the
  harness's `recordDelta` contract in `src/backend/testUtils/steamServicesOracle/harness.ts`) puts the documented
  difference in `<family>/deltas.json`. The replay then derives the new expectation from the recording by a rule,
  never by hand.
- Q-04 `refresh/deltas.json` holds exactly one key. `BACKFILL_DELTA` (P-03, 90-13) is an older difference that is
  already named where the replay applies it. Moving it into the file is outside this item, so it stays as it is, and
  the guard test is scoped to the refused-apply rule.
- Q-05 The sibling todo `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame` is context only and is not
  fixed here. The new order still runs the same compare-and-set against the same `sent` copy, so that todo's window
  is unchanged.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
@.planning/todos/pending/2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame.md
@src-tauri/crates/gamelib-steamsvc/src/refresh.rs
@src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
@src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/refresh--apply-throws-sync-failed.json

Read only for the pattern, and edit none of them: `tests/golden_redeem.rs` (its guard test
`the_documented_deltas_are_exactly_those_this_replay_treats_differently` and the `DELTAS`/`DELTA_QUICK` constants),
`tests/golden_client_setup.rs` (a rule applied to every case that changes exactly the named cases, with
`ERROR_PERCENT_DELTAS`), and `tests/fixtures/golden/redeem/deltas.json` (the reason style).

Interfaces the executor uses. All exist today and none changes signature:
- `apply_metadata_updates(store: &Store, clock: &dyn Clock, sent: &Json, updates: &Json) -> MetadataApply` in
  `gamelib_steamsvc::refresh_inputs`. It never returns an error: a refused or stale entry is only counted.
- `snapshot_metadata(store: &Store) -> Json` in `gamelib_steamsvc::refresh_inputs` (pub). It returns a deep copy
  with every `__timestamp` key left out.
- `OwnerPort::apply_refresh(&self, RefreshInput) -> Result<RefreshReply, String>` (`src/ports.rs`).
- `Json::to_value(&self) -> serde_json::Value` (`gamelib-store/src/json.rs`).
- `tests/common`: `GOLDEN_ROOT` ("tests/fixtures/golden"), `load_family`, `Case::seed_metadata() -> Option<&Value>`,
  `Case::rust_calls() -> Vec<Value>`, `Step::result() -> &Value`, `report`.
- In `golden_refresh.rs`: `ScriptedOwner` (its `take` sees every owner call), `fixture(entries, shutdown, keyring_reads)`
  (the tracer's profile, which opens the `steam_metadata` store and passes it to `RefreshDeps`), `case_named`,
  `last_refresh_call`, `ts_writes(case, call)`, `TRACER` (`refresh--granted-cm-one-native`).

The recordings this plan relies on (measured 2026-12-04):
- `refresh--apply-throws-sync-failed` (linux). Seed `steam_metadata["10"]` has no `metacritic_score`. The reply's
  `metadataUpdates["10"]` adds `metacritic_score: 70`. `steamlib_apply_refresh` carries `reject: "steamlib apply
  refused"`. The recorded result metadata holds the 70, which is the old order's effect.
- `refresh--mac-apply-failure-not-a-fallback` (darwin) also has a rejected apply. Its `metadataUpdates` is `{}` and
  it has no seed metadata, so its recorded metadata is `null` and the new order changes nothing there.
- `refresh--granted-cm-one-native` (the tracer, linux) has seed `["10"]` without `metacritic_score`, the update
  `["10"]` with `metacritic_score: 88`, and an apply reply with `needsReconcile: []`.
- `refresh--needs-reconcile-after-refresh` (linux) has the same roots as the tracer (native root
  `<HOME>/.local/share/Steam`, no bottle, no bridge). Its apply reply has `needsReconcile: ["20", "30"]` and one
  `steamlib_reconcile` entry with `mode: afterRefresh` and `appIds: ["20", "30"]`.
- No recording has both `metadataUpdates` and an after-refresh reconcile. That is why the order test below builds
  its script from these two recordings.

Conventions: load `Skill("gamelib-conventions")` before writing a `<verify>`-relevant file or the todo. Prettier was
measured for every path of this plan on 2026-12-04 with `npx prettier --file-info`:
- `refresh.rs` and `golden_refresh.rs` report `"ignored": false` with `"inferredParser": null`. Prettier has no Rust
  parser, so `cargo fmt` is their formatter.
- `refresh/deltas.json` and everything under `.planning/` report `"ignored": true`. A prettier check over them would
  prove nothing, so it is left out on purpose.

The working tree has changes that are not this plan's: modified `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
modified `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, and untracked
`.planning/` directories. Sibling batch items may commit between this plan's steps. Stage only the paths this plan
names, never `git add -A` or `git add .`, and never restore, stash or commit anyone else's changes.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A refused Refresh apply leaves steam_metadata unchanged (library first, metadata second, reconcile last)</name>
  <files>src-tauri/crates/gamelib-steamsvc/src/refresh.rs, src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json</files>
  <behavior>
    - Replay, `refresh--apply-throws-sync-failed`: the metadata file after the run equals the case's seed metadata (no `metacritic_score` on app 10). The rejection text, the emits (`syncing`, then `failed`/`sync-failed`), the call trace (acquire, licences, refresh, apply, release) and the config document are still the recorded ones.
    - Replay, every other case: unchanged, including `refresh--mac-apply-failure-not-a-fallback` (its expectation stays `null`) and the `BACKFILL_DELTA` handling.
    - Order test, scripted from the tracer plus `refresh--needs-reconcile-after-refresh`'s `needsReconcile` and reconcile entry: at the `steamlib_apply_refresh` call the metadata store's entry 10 equals the tracer's seed entry 10. At the `steamlib_reconcile` call it equals the tracer's recorded update for 10. The two differ, so the test cannot pass vacuously.
    - Guard test: `refresh/deltas.json` names exactly `REFUSED_APPLY_DELTAS`. Applied to every case of the family, the rule changes exactly those cases. No case the rule applies to has a TypeScript write injected. Each reason is longer than 150 characters, names `261204-nnh` and holds no home path.
  </behavior>
  <action>
**Step 0, the baselines (before any edit).** Record each count for the SUMMARY:
- `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast`: the passed and failed totals for the whole crate, and the `golden_refresh` binary's own line. Expect 0 failed. If anything already fails, record it and do not fix it.
- `cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short 2>&1 | grep -cE 'gamelib-steamsvc.*: (warning|error)'`: the warning count.
- `pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts`: the pass count.

**RED: the tests and the delta first (`golden_refresh.rs`, `refresh/deltas.json`), per Q-03 and Q-04.**
- Add `const REFUSED_APPLY_DELTAS: &[&str] = &["refresh--apply-throws-sync-failed"];` and `const DELTA_QUICK: &str = "261204-nnh";`, with doc comments in the style of `golden_redeem.rs`.
- Add `fn refused_apply_metadata(case: &Case) -> Option<Value>`. When any of `case.rust_calls()` is a `steamlib_apply_refresh` entry carrying `reject`, it returns `Some(seed)`: `case.seed_metadata()` cloned, or `Value::Null` when there is none. Otherwise it returns `None`. Its doc comment states the rule: a Refresh whose library apply was refused writes no `steam_metadata` entry, so the file is its seed.
- In `replay`, take the starting `want_metadata` from `refused_apply_metadata(case)` and fall back to `step.result()["metadata"]`. Leave the `BACKFILL_DELTA` block after it exactly as it is.
- Give `ScriptedOwner` two new fields: `metadata: Option<Arc<Store>>` and `seen: Mutex<Vec<(String, Value)>>`. Add a builder, `with_metadata(self, store: Arc<Store>) -> ScriptedOwner`. In `take`, before the queue is read, when `metadata` is `Some`, push the channel name and `snapshot_metadata(&store).to_value()`. Import `snapshot_metadata` from `gamelib_steamsvc::refresh_inputs`.
- In `fixture()`, give the owner `.with_metadata(store.clone())` before the store moves into `RefreshDeps`. Leave `replay`'s own owner without it.
- Add the order test `a_refresh_writes_steam_metadata_after_the_library_apply_and_before_the_reconcile`: `#[tokio::test(start_paused = true)]`, in the section after `a_reply_with_no_games_never_replaces_the_library_with_nothing`.
  - Build its entries from `case_named(TRACER).rust_calls()`. Replace the `steamlib_apply_refresh` entry's `reply.needsReconcile` with the one `refresh--needs-reconcile-after-refresh` recorded. Insert that case's recorded `steamlib_reconcile` entry right after the apply entry, verbatim. Both values come from the recording, not from hand-typed JSON.
  - Run it with `fixture(entries, Shutdown::new(), 1)`, arm the trigger with `note_refresh_trigger(None, Some("action-icons-refresh-button"))`, and expect `Ok`.
  - Then `f.owner.finish()` and `f.cm.finish()` must both be `Ok`, and `seen` must hold the channels `steamlib_apply_refresh` then `steamlib_reconcile`.
  - Entry 10 in the first snapshot must equal the tracer's `seed_metadata()["10"]`. Entry 10 in the second must equal the tracer's recorded `steamcm_refresh` reply `result.metadataUpdates["10"]`. Assert first that those two recorded values differ.
- Add the guard test `the_documented_deltas_are_exactly_the_cases_the_refused_apply_rule_changes`, modelled on `golden_redeem.rs`'s guard. It reads `GOLDEN_ROOT/refresh/deltas.json` under `CARGO_MANIFEST_DIR` and checks:
  - The sorted keys equal the sorted `REFUSED_APPLY_DELTAS`.
  - Over every case of `load_family("refresh")`, the ids where `refused_apply_metadata` is `Some` and differs from the recorded `result.metadata` equal the table. This is the non-vacuity half: the recorded value differs from the expectation.
  - For every case where the rule is `Some`, `ts_writes(case, call)` over `last_refresh_call(&case.rust_calls())` is empty, so the seed is the exact state before the apply.
  - Each reason is a string longer than 150 characters, contains `DELTA_QUICK`, and contains none of `/Users/`, `/home/` or a backslash `Users` path.
- Extend the module doc. Add a paragraph in the style of `golden_redeem.rs`: one case is replayed as a documented delta (quick 261204-nnh, `refresh/deltas.json`, `REFUSED_APPLY_DELTAS`). The recordings stay as the TypeScript wrote them. The rule is stated once, and `BACKFILL_DELTA` stays named where it is applied (Q-04).
- Write `tests/fixtures/golden/refresh/deltas.json`: one key, `refresh--apply-throws-sync-failed`, as two-space JSON with a trailing newline, the shape `recordDelta` writes and `redeem/deltas.json` holds. Its reason, in plain sentences:
  - Quick 261204-nnh.
  - The recorded TypeScript (`applyRustRefreshResult` in `rustRefresh.ts`) wrote the Refresh's `steam_metadata` updates under the capture lock before `steamlib_apply_refresh`. So when the owner refused the apply, the file held the Refresh's update (`metacritic_score` 70 for app 10) while the library was unchanged, and the Refresh reported `sync-failed`.
  - The Rust applies the library through the owner first, then the `steam_metadata` updates under the compare-and-set, then the after-refresh reconcile, which reads `steam_metadata`. A refused apply therefore writes no `steam_metadata` entry.
  - The replay derives the expectation from the recording by one rule, never by hand: a case whose recorded `steamlib_apply_refresh` carries a reject expects its seed metadata file. Only the metadata file differs. The rejection text, the emits, the call order and the config document are the recorded ones.
  - `refresh--mac-apply-failure-not-a-fallback` is not a delta, because its reply held no `metadataUpdates` and it seeded no metadata file.
  - `rustRefresh.ts` went in 90-18, so this case is never re-recorded and this delta is its record.
- Do not edit any recorded case file or `MANIFEST.json`.
- Run `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_refresh`. Expect exactly two failures, and record both lines for the SUMMARY:
  - `refresh_replays_what_the_typescript_recorded`, with `refresh--apply-throws-sync-failed step 0: the metadata file was ... expected ...`. The file still holds the 70.
  - The order test, whose first snapshot already holds the tracer's update.
  - The guard test must pass at RED. If a third test fails, stop and find out why before going on.

**GREEN: the order (`refresh.rs`), per Q-01.**
- In `Run::apply_result`, keep the `games` check first, so a reply with no games still returns its `Err` before any write.
- Then call `self.svc.owner.apply_refresh(...)` with `?`, so a refusal returns before any metadata is touched.
- Then build `updates` from `metadataUpdates` and call `apply_metadata_updates(&self.svc.metadata, &*self.svc.clock, sent, &updates)`.
- Then run the after-refresh reconcile when `needs_reconcile` is not empty, as today.
- No call is added or removed, and no signature changes. Inside the function body, do not put the three call names in comments; the order check in `<verify>` reads the code lines.
- Rewrite the doc comment on `apply_result`. It names the order (library through the owner, then the `steam_metadata` entries under the compare-and-set, then one reconcile over the appIds the owner did not hold) and gives both reasons:
  - The library goes first so a refused apply leaves `steam_metadata` as it was. Name quick 261204-nnh, and say the TypeScript wrote the metadata first, which is now the `refresh--apply-throws-sync-failed` delta in `refresh/deltas.json`.
  - The metadata goes in before the reconcile because the reconcile reads it (`is_bridge_authoritative`).
  - Keep the existing sentence about what an `Err` is.
- In the module doc's first paragraph, change "applies the answer (the `steam_metadata` entries through [`apply_metadata_updates`], the library through [`OwnerPort`])" so it gives the library first and the metadata second. Leave the D-17 paragraph as it is.
- Do not touch `gamelib-steamlib`. Sibling item 261204-nnf edits that crate, and its stale doc line about where the metadata writes live is out of this item's scope.

Run every command in `<verify>`. Then commit exactly the three paths, staged by name:
`fix(quick-261204-nnh): a Steam Refresh writes steam_metadata after the library apply, so a refused apply leaves it unchanged`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_refresh   # EXPECT 0 failed; two more passed than at step 0 (the order test and the guard test), and refresh_replays_what_the_typescript_recorded passes over every manifest case</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT 0 failed; the crate total is step 0 plus two</automated>
    <automated>awk '/async fn apply_result/{f=1} f && !/^[[:space:]]*\/\// && /apply_refresh\(/{printf "lib "} f && !/^[[:space:]]*\/\// && /apply_metadata_updates\(/{printf "meta "} f && !/^[[:space:]]*\/\// && /ReconcileKind::AfterRefresh/{printf "rec "} f && /^    }$/{exit}' src-tauri/crates/gamelib-steamsvc/src/refresh.rs   # EXPECT exactly "lib meta rec ": in the code lines of apply_result the owner apply comes first, the metadata second, the reconcile last</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. This is the formatter for both Rust files: prettier has no Rust parser, and deltas.json is prettier-ignored (both measured 2026-12-04), so this task carries no prettier check</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short 2>&1 | grep -cE 'gamelib-steamsvc.*: (warning|error)'   # EXPECT the same count as step 0 (grep prints 0 and exits 1 when both are zero)</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/oracle/steamSvcRefresh.oracle.test.ts   # EXPECT 0 failed and the step 0 pass count: the retired oracle's folder check skips deltas.json (harness RESERVED set)</automated>
    <automated>test ! -e src/backend/storeManagers/steam/library/rustRefresh.ts && ! grep -rlE "from '[^']*library/rustRefresh'" src meta   # EXPECT exit 0 and no output: the TypeScript original is gone and nothing imports it (Q-02)</automated>
    <automated>out=$(git log --format= --name-only --grep='quick-261204-nnh' -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden) && test "$(printf '%s\n' "$out" | sort -u)" = src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/refresh/deltas.json   # EXPECT exit 0 after the commit: no recorded case and no MANIFEST.json changed</automated>
  </verify>
  <done>`Run::apply_result` applies the library first, the `steam_metadata` updates second and the after-refresh reconcile last, and its doc comments say why. The two RED failures were recorded and both tests now pass. The guard test pins `refresh/deltas.json` to the one case the rule changes. The crate is green at step 0 plus two, and clippy and the retired oracle are unchanged. One commit holds exactly the three paths.</done>
</task>

<task type="auto">
  <name>Task 2: Close the todo with a Resolution</name>
  <files>.planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md, .planning/todos/completed/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md</files>
  <action>
`git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` under the same file name. Leave its
frontmatter and body unchanged. Append a `## Resolution (2026-12-04)` section in plain sentences, saying only what was
run:
- Quick 261204-nnh and the Task 1 fix commit's short sha.
- The order now: the library through the owner, then the `steam_metadata` updates under the compare-and-set, then the after-refresh reconcile. Why the metadata stays before the reconcile (Q-01: the reconcile reads it through `is_bridge_authoritative`). Of the todo's two options, the library-first one was taken, not the rollback, because the compare-and-set makes the second order safe.
- Where the todo was not exact. `rustRefresh.ts` was already deleted in 90-18 (`7fcd36862`), so there was no TypeScript side to keep in parity (Q-02). The golden was not re-recorded or edited: the difference is the one entry in `refresh/deltas.json`, and the replay derives it by a rule (Q-03). `refresh--mac-apply-failure-not-a-fallback` did not change, because it carries no metadata updates.
- Evidence: the step 0 counts, the two RED failure lines, the GREEN counts (`golden_refresh` and the whole crate), the clippy count before and after, and the retired oracle's pass count.
- The residual, accepted. If the process dies between the library write and the metadata write, the library is new and the metadata cache is old until the next Refresh rewrites it. That is the reverse of the old window, and it is the cache, not the library, that lags.
- The related todo `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame` stays open and is unchanged by this order (Q-05).
- Owed, not run: no live check. The production owner's `apply_refresh` never refuses, so a running app cannot show the window. The replay and the order test are the evidence.

Commit the move by its two paths:
`docs(quick-261204-nnh): close the Refresh metadata-before-apply todo`.

Then run `graphify update .` (CLAUDE.md, after code changes) and report its result. Do not commit `graphify-out/`
unless `git status` shows tracked files changed there. Do not push. Do not write `STATE.md`, `ROADMAP.md` or the
batch's `BATCH.json`: the batch coordinator owns them.
  </action>
  <verify>
    <automated>t=2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail; test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-04)' ".planning/todos/completed/$t.md" && grep -q '^ready: code$' ".planning/todos/completed/$t.md"   # EXPECT exit 0 and no output: moved, resolved, frontmatter kept</automated>
    <automated>pnpm -s planning-gates   # EXPECT every gate passed (12/12 at quick 261203-nwy); run with a 300000 ms timeout</automated>
    <automated>git status --short -- src-tauri/crates/gamelib-steamsvc .planning/todos   # EXPECT no output: everything this plan wrote is committed</automated>
  </verify>
  <done>The todo is in `completed/` with a Resolution that names the commit, the order, the two decisions it was not exact about, the evidence and what is owed. The planning gates pass, two commits exist for quick 261204-nnh, and `graphify update .` was run.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high. Threat IDs continue the quick's own namespace (`T-nnh-NN`).

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam CM reply -> `Run::apply_result` | the owned-apps answer and its `metadataUpdates`, untrusted network data already shape-checked (`games` must be an array) |
| `gamelib-steamsvc` -> library owner (`OwnerPort`) | the only writer of `steam_library` (D-17); it may refuse an apply |
| `gamelib-steamsvc` -> `steam_metadata` store | a cache written only through the compare-and-set `apply_metadata_updates` |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-nnh-01 | Tampering | `Run::apply_result`: a refused library apply leaving new metadata over an old library (the todo's defect) | low | mitigate | The owner apply runs first, with `?`, so a refusal returns before `apply_metadata_updates`. The `refresh--apply-throws-sync-failed` replay asserts the metadata file equals its seed, and the guard test pins that delta to the recording |
| T-nnh-02 | Tampering | the after-refresh reconcile reading stale `steam_metadata` (the bridge-authoritative verdict on a Mac) if the metadata write slid past it | low | mitigate | The metadata write sits between the apply and the reconcile (Q-01). The order test reads the store at each owner call and fails if the reconcile sees the seed, and the `awk` check in Task 1 pins the order of the code lines |
| T-nnh-03 | Tampering | a stale Refresh overwriting a concurrent TypeScript `steam_metadata` write | low | accept | Unchanged by this plan: the same `set_if_unchanged` compare against the same `sent` copy runs. The queued-frame window is the open todo `2026-12-02-steam-metadata-refresh-apply-races-queued-ts-frame` (Q-05) |
| T-nnh-04 | Repudiation | a process death between the library write and the metadata write leaves the metadata cache older than the library | low | accept | The metadata is a cache that the next Refresh rewrites, and `apply_metadata_updates` cannot fail the run. Recorded as the residual in the Resolution |
| T-nnh-05 | Information disclosure | the new `deltas.json` reason and test messages | low | mitigate | Synthetic ids and values only. The guard test asserts the reason holds no home path, no log line is added, and `refresh.rs`'s counts-only logging rule is untouched |
| T-nnh-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- The whole `gamelib-steamsvc` crate passes at its step 0 count plus two, and every `golden/refresh` manifest case replays.
- In `apply_result`'s code lines the order is the owner apply, then the metadata apply, then the after-refresh reconcile.
- `refresh/deltas.json` is the only path under `tests/fixtures/golden` in this quick's commits. No recording and no `MANIFEST.json` changed.
- The retired refresh oracle passes unchanged, and the TypeScript original is absent and not imported.
- The todo is closed with a Resolution, `pnpm -s planning-gates` passes, and `git status` still shows the two pre-existing modified files that are not this plan's, unstaged.
</verification>

<success_criteria>
- A Refresh whose library apply is refused leaves `steam_metadata` byte for byte as it was, proven by the replay of the recorded refusal under its documented delta.
- A Refresh whose apply succeeds writes the same metadata as before, after the library and before the reconcile, proven by the order test.
- Two commits for quick 261204-nnh: the fix (three paths) and the todo close (two paths).
</success_criteria>

<output>
Create `.planning/quick/261204-nnh-fix-todo-planning-todos-pending-2026-12-02-steam-refresh-wri/261204-nnh-SUMMARY.md` when done
</output>
