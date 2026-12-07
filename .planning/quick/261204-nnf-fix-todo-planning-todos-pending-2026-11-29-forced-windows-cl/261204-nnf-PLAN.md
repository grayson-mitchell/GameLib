---
phase: quick-261204-nnf
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/src/sink.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
  - .planning/todos/pending/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
  - .planning/todos/completed/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
  - .planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md
files_deleted:
  - .planning/todos/pending/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
autonomous: true
requirements: ["quick:261204-nnf"]

must_haves:
  truths:
    - "A `forcedWindowsViaBottleCleared` event whose clear writes (the `steam_metadata` flag was exactly `true`) is followed by one `pushGameToLibrary` of the library entry as held, when the owner holds one. Nothing in the entry changes: `rev`, `persist_writes()`, the mirror and the `steam_library` bytes stay as they were, because the flag is not mirrored into the entry (grep-verified in Task 1). At 8e09aaf01 the clear pushed nothing"
    - "A clear that writes nothing (the flag is `false` or absent, or there is no metadata entry) pushes nothing, and a clear for an app the library does not hold clears the flag and pushes nothing (the owner never fabricates an entry)"
    - "In the `steamlib_uninstall_observe` op, a confirmed-absent bottle or bridge manifest whose survivor probe defers (a root read is `Unknown`) pushes the entry as held after the clear. Every other arm keeps exactly one push, the uninstall edit's own, so `write_sites--poll-uninstall-forced-windows-cleared` and the other ten uninstall recordings replay unchanged"
    - "Every recording under `golden/`, `cases.json` and both MANIFESTs are byte-identical to 8e09aaf01. The changed expectation is three named entries in `golden/poll_events/deltas.json` (the three recorded clears of a `true` flag over a held entry), recorded and committed RED before the fix (D-20). The replay fails if a named push delta stops pushing, and if an unnamed case pushes after a clear"
    - "No TS file changes, and `steamLibPortComplete.test.ts` stays green"
    - "The todo is in `.planning/todos/completed/` with a `## Resolution` section. The renderer half the Rust push cannot reach (the game page's bridge-route row refetches only when `[runner, app_name]` changes) is filed as a new pending todo with `severity: minor`, `platform: any` and `ready: code`, once confirmed. `pnpm planning-gates` passes"
  artifacts:
    - path: src-tauri/crates/gamelib-steamlib/src/reconcile.rs
      provides: "`clear_forced_windows` answering whether it wrote, the `push_held` helper, and the deferral push in `uninstall_absent`"
      contains: "fn push_held"
    - path: src-tauri/crates/gamelib-steamlib/src/sink.rs
      provides: "The `ForcedWindowsViaBottleCleared` arm pushing the entry as held after a clear that wrote"
      contains: "push_held"
    - path: src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
      provides: "The three recorded clears the owner now follows with a push, each with its reason"
      contains: "poll_events--forcedWindowsViaBottleCleared-corpus"
    - path: src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
      provides: "The replay's push expectation derived from the recording, the four-list delta guard, and the no-library-entry pin"
      contains: "PUSH_DELTAS"
    - path: src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
      provides: "The deferral pin: a deferred observation pushes the entry as held after a clear, and nothing otherwise"
      contains: "AcfState::Unknown"
    - path: .planning/todos/completed/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
      provides: "The closed todo with its Resolution"
      contains: "## Resolution ("
  key_links:
    - from: src-tauri/crates/gamelib-steamlib/src/sink.rs
      to: src-tauri/crates/gamelib-steamlib/src/reconcile.rs
      via: "The `ForcedWindowsViaBottleCleared` arm calls `clear_forced_windows` and, when it answers true, `push_held`"
      pattern: "clear_forced_windows\\(&app_id\\)"
    - from: src-tauri/crates/gamelib-steamlib/src/reconcile.rs
      to: src-tauri/crates/gamelib-steamlib/src/owner.rs
      via: "`push_held` reads `self.get(app_id)` and queues it through `Owner::emit(\"pushGameToLibrary\", ...)`, the UpdateDone arm's re-push shape, so it bumps no `rev` and sends no mirror frame"
      pattern: "fn push_held"
    - from: src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
      to: src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
      via: "`delta_ids(\"poll_events\")` must equal TRUNCATION_DELTAS, REPLY_DELTAS, REFUSAL_DELTAS and PUSH_DELTAS together, with no id in two lists and every reason longer than 100 characters"
      pattern: "PUSH_DELTAS"
---

<objective>
Close the todo `2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale` (severity minor, platform
any, ready code).

`Owner::clear_forced_windows` (`reconcile.rs:890`) sets `steam_metadata[appId].forcedWindowsViaBottle` to `false`
through `set_metadata_subkey` and pushes nothing. It has two callers: the poll sink's `ForcedWindowsViaBottleCleared`
arm (`sink.rs:108`, the production Rust poll) and `uninstall_absent` (`reconcile.rs:792`, behind the
`steamlib_uninstall_observe` op the TS `uninstallPolling.ts` still calls). 89-01 recorded the TS behaviour as the five
`poll_events--*forcedWindowsViaBottleCleared*` cases (every one with `"emits": []`), the owner copied it under D-20, and
89-21 filed it.

Purpose: after a clear that wrote, the renderer gets the entry pushed, so nothing waits for the next tick or Refresh.
Output: the named golden push deltas and their replay expectation (committed RED first), the push after the clear in
both callers, pins for the deferral path and the no-entry case, the todo in `completed/`, and one new todo for the
renderer-side refetch.

## Decisions recorded

**The flag is not mirrored into the library entry, so nothing is persisted.** Grep at 8e09aaf01:
`forcedWindowsViaBottle` appears in `src-tauri/crates` only in `gamelib-steamlib/src/metadata.rs` (doc and a key
test), `reconcile.rs` (the clear) and tests. In TS it appears only in `src/backend/storeManagers/steam/*` (the
`SteamMetadata` type in `stores.ts`, `gameEligibility.ts`'s `isForcedWindowsViaBottle`, which reads
`steamMetadataStore`), and never in a `GameInfo` type under `src/common`. The renderer sees it only through IPC
(`getSteamBridgeRoute` -> `bridgeRouteVerdict.ts:71`). So "persist it if the flag is mirrored into the entry" resolves
to: not mirrored, nothing to persist. The push is the entry as held, the same shape as the sink's UpdateDone arm
(`sink.rs:82-90`: "A completed update re-pushes the entry as held; nothing about it changed"). It bumps no `rev`,
sends no mirror frame and writes no `steam_library` byte. Task 1 re-runs the grep before the fix commit.

**Where the push goes (Claude's discretion, smallest behaviour-correct option).** Pushing inside `clear_forced_windows`
would also push in the observe op, where the uninstall's own `edit_existing` pushes the cleared entry a moment later
in every arm but one. That would put a push of the still-installed entry ahead of it and change
`write_sites--poll-uninstall-forced-windows-cleared`'s recorded events for no gain. So:
- `clear_forced_windows` answers `bool`: true exactly when `set_metadata_subkey` answered `Ok(true)`. Its early return
  and both log lines are unchanged.
- A new `pub(crate) fn push_held(&self, app_id: &str)` in the same `impl Owner` block queues
  `pushGameToLibrary` with `self.get(app_id)` when the owner holds the entry, and does nothing otherwise.
- The sink arm pushes whenever the clear wrote. It cannot know whether an `uninstalled` event follows: the steampoll
  sends the clear first, then either `Uninstalled` in the same tick or, when a root read is `Unknown`, nothing
  (`gamelib-steampoll/src/uninstall.rs:146-181`). In the common tick the renderer therefore gets the entry as held and
  then the uninstalled entry, back to back. That is correct (each is the entry as held at that point), and it is the
  only way to cover the deferring tick.
- `uninstall_absent` pushes only on its deferral return (`reconcile.rs:804-810`), where no uninstall edit follows.
- A read-only `steam_metadata` store answers `Ok(true)` without writing (`metadata.rs:106-108`), so a clear there still
  pushes the unchanged entry. That is harmless and is accepted as is.
- The sink's UpdateDone arm is left as it is (out of scope).

**"Record a golden case first".** The five recorded clear cases already exist, and the oracle that recorded them was
deleted in Phase 89, so they cannot be re-recorded and must not be edited. As in quick 261204-9na and 261204-5kw, "the
golden case first" means two things, committed RED before `reconcile.rs` or `sink.rs` changes:
- three named entries in `golden/poll_events/deltas.json`, one for each recorded clear of a `true` flag over a held
  entry: `poll_events--edge-09-forcedWindowsViaBottleCleared`, `poll_events--forcedWindowsViaBottleCleared-bridge-authoritative`
  and `poll_events--forcedWindowsViaBottleCleared-corpus` (a planning scan of all 62 cases found exactly these three;
  `-flag-false` and `-no-metadata-entry` write nothing and must keep `"emits": []`);
- the replay expectation, derived from the recording.

The deferral path in the observe op has no recording (`write_sites--poll-uninstall-read-unknown` fails the source read,
before any clear), so its pin is a direct test written RED first in Task 2.

**TS twin (D-20): none, and no TS change.** `clearForcedWindowsViaBottle` (`gameSessionState.ts:342`) has no production
caller (grep: only its definition, a doc mention in `bridgeVerdict.ts:197`, and tests). It is not on the port gate's
FORBIDDEN list and is not touched.

**Found while planning, filed, not fixed (Task 3).** The renderer's only long-lived view of the forced verdict is the game
page's bridge-route row: `AppleWikiInfo.tsx:43-62` fetches `getSteamBridgeRoute` in an effect keyed on
`[gameInfo.runner, gameInfo.app_name]`. A `pushGameToLibrary` of the same app (this fix's, or an uninstall's) changes
neither, so the row's route, reason and `installedIn` stay as fetched while the tab is open. The Rust push cannot reach
that. It is a renderer change, so it gets its own todo.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@CLAUDE.md
@.planning/todos/pending/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md
@.planning/quick/261204-9na-fix-todo-planning-todos-pending-2026-11-29-mac-arch-32-verdi/261204-9na-PLAN.md
@src-tauri/crates/gamelib-steamlib/src/reconcile.rs
@src-tauri/crates/gamelib-steamlib/src/sink.rs
@src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs
@src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json
@src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/poll_events--forcedWindowsViaBottleCleared-corpus.json

<interfaces>
Owner, reconcile group (`src/reconcile.rs`, 1008 lines at 8e09aaf01):
- `fn uninstall_absent(&self, fs, app_id, source, roots, bridge_authoritative) -> OpReply` (783-886):
  - 791-793: `if matches!(source, AcfSource::Bottle | AcfSource::Bridge) { self.clear_forced_windows(app_id); }`
  - 799-830: the survivor probe; its `AcfState::Unknown` arm (804-810) logs
    `uninstall observation could not read the {} root for app {app_id}; deferring` and `return self.unchanged(app_id);`
  - 833-885: three arms, each `edit_existing(...)`, which pushes `pushGameToLibrary` whenever the entry is held
    (`owner.rs:556-627`; the edit closure is wrapped to answer `true`).
- `pub(crate) fn clear_forced_windows(&self, app_id: &str)` (888-906): an early return unless
  `metadata_entry(app_id)` holds `forcedWindowsViaBottle == Json::Bool(true)`, then `set_metadata_subkey(app_id,
  "forcedWindowsViaBottle", Json::Bool(false))` with an `Ok(_)` log and an `Err(e)` log.
- `fn emit_status` (908-913), `fn unchanged(&self, app_id) -> OpReply` (915-921).
- `Owner::emit(&self, channel: &'static str, args: Vec<Value>)` (`owner.rs:449`) queues behind queued effects and
  kicks. `Owner::get(app_id) -> Option<Json>`, `Json::to_value()`.

Sink (`src/sink.rs`):
- The UpdateDone arm's re-push (82-90): `if let Some(entry) = self.get(&app_id) { self.emit("pushGameToLibrary",
  vec![entry.to_value()]); }`.
- The clear arm (108-110): `StateEvent::ForcedWindowsViaBottleCleared { .. } => { self.clear_forced_windows(&app_id); }`.

Replay (`tests/golden_poll_events.rs`, 735 lines at 8e09aaf01):
- Module header bullets (1-32); constants (52-69): `TS_ONLY_CHANNELS`, `TRUNCATION_DELTAS: [&str; 2]`,
  `REPLY_DELTAS: [&str; 1]`, `REFUSAL_DELTAS: [&str; 1]`; `settled` (72-81); `recorded_metadata` (83-94);
  `struct Replayed { compared, reply_differs, refused }` (96-104).
- `replay_case` (176-372): keeps `recorded_entries` (seed, then each step's `entryAfter`) and `recorded_meta` (seed, then
  each step's `files.steam_metadata`). It computes `refused` before applying, captures `texts_before`, `rev_before`
  and `writes_before`, applies through `owner.apply(event_of(input)).await`, checks the reply, flushes, checks the entry,
  builds `want_emits` from `golden_events(step)` (filtered by `!refused` and `TS_ONLY_CHANNELS`), and compares with
  `fx.recording.take_emits()` (message `"{id}: step {n}: emits"`). It then checks frames, reports and the three
  files' bytes against `fileSha256`.
- Main test (374-448) asserts `refused` and `reply_differs` against their lists. Guard (450-483) chains the three lists,
  asserts disjointness, `delta_ids("poll_events") == want`, every id is a case, and every reason is longer than 100 chars.
- Direct tests start at 494. `Fixture::new`, `fx.seed(&[...], Some(PINNED_NOW_MS))`, `fx.seed_metadata(&[(String,
  Json)])`, `fx.open(Handle)`, `fx.file_text(name)`, `fx.recording.take_emits()/take_frames()/log_lines()`, `game(id)`,
  `parse_text`, `owner.metadata_entry`, `owner.rev()`, `owner.persist_writes()`, `owner.flush(Duration)`.
- `slice_cases` sorts by id, so the first push-delta case replayed is `poll_events--edge-09-forcedWindowsViaBottleCleared`.

Write sites (`tests/golden_write_sites.rs`, 728 lines at 8e09aaf01):
- `struct ScriptedStates { states: HashMap<&'static str, AcfState> }` (153-196); an unscripted source reads
  `AcfState::Absent`.
- The uninstall replay (299-470) seeds metadata when the case has some and compares the `Timeline` events in order.
  It covers `write_sites--poll-uninstall-forced-windows-cleared` (bottle, flag `true`, no survivor), so it pins one
  push in the non-deferral path.
- `a_confirmed_absent_bottle_clears_the_forced_windows_flag_and_nothing_else` (614-688) shows the seeding idiom
  (`slice_cases("write_sites")`, `seed_of`, `seed_metadata_of`, `PollRoots`, `uninstall_observe_with`, `counting_host`,
  `Counts::of("steam_metadata")`).
- Its guard (690-728) requires every `write_sites/deltas.json` reason to name `261203-qap`. This plan adds no
  write_sites delta.

Port gate (`src/backend/__tests__/steamLibPortComplete.test.ts`): it scans `.rs` code under `src-tauri/crates` with comments
stripped and string literals kept, for FORBIDDEN whole words including `steamPollStateEvent`, `AckReply`, `Outbox`,
`macArchCheckNeeded` and `applyMacArchVerdict`. `golden_poll_events.rs`, `golden_write_sites.rs`, `reconcile.rs` and
`sink.rs` are all scanned. JSON is not scanned.

Measured on this host at 8e09aaf01 (2026-12-04), from `src-tauri`, with the user's uncommitted `boot_bounds.rs` edit in
the tree:
- `cargo test -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_write_sites --test dispatch`: lib 39,
  golden_poll_events 10 (`golden poll_events: compared 62 floor 62`), golden_write_sites 5, dispatch 20, all passed.
- `cargo clippy -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_write_sites -- -D warnings`: clean.
- `rustfmt --check --edition 2021` over the four `.rs` files in `files_modified`: exit 0.
- `npx prettier --file-info`: `reconcile.rs` reports `{ "ignored": false, "inferredParser": null }` (no prettier parser);
  `deltas.json` and the pending todo path report `{ "ignored": true, "inferredParser": null }`.
- Golden scan of the five recorded clear steps (seed metadata flag, entry before):
  `edge-09` true/held, `-bridge-authoritative` true/held, `-corpus` true/held, `-flag-false` false/held,
  `-no-metadata-entry` no metadata/held. Every one records `"emits": []`.
- The batch base is 8e09aaf01 (BATCH.json `base_revision`).
</interfaces>
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: Name the three recorded clears of a true flag as golden push deltas (RED), then push the entry as held from the sink after a clear that wrote</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json, src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs, src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/src/sink.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs lines 1 to 483 (header, constants, replay_case, main test, guard)
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs lines 783 to 922
    - src-tauri/crates/gamelib-steamlib/src/sink.rs lines 1 to 130
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/deltas.json (the file shape: tab indent, one key per line)
  </read_first>
  <behavior>
    - Replay (RED at 8e09aaf01). This applies to an applied, not stale, `forcedWindowsViaBottleCleared` step whose
      recorded metadata before it holds `forcedWindowsViaBottle` exactly `Json::Bool(true)` for the step's app, and whose
      recorded entry before it exists. The before-state comes from `recorded_meta` and `recorded_entries`, the maps the
      replay already keeps from the recording, never from the owner. Such a step expects:
      - the recorded emits, followed by exactly one `("pushGameToLibrary", vec![<recorded entry before the step>.to_value()])`;
      - the recorded `entryAfter`, which must equal the recorded entry before the step (asserted, so the clear changing
        an entry would show);
      - `owner.rev()` and `owner.persist_writes()` unchanged across the step;
      - the bytes of all three files equal to the recorded `fileSha256` (the normal branch: no persist, metadata as
        recorded);
      - the recorded reply title.

      With the deltas recorded and the owner unchanged, `golden_poll_events_replay_through_the_state_sink` fails with
      `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits`.
    - `-flag-false` and `-no-metadata-entry` keep `"emits": []`, so a push there fails the replay.
    - Guards:
      - A case has a pushing step exactly when it is in PUSH_DELTAS.
      - `delta_ids("poll_events")` equals TRUNCATION_DELTAS, REPLY_DELTAS, REFUSAL_DELTAS and PUSH_DELTAS together, with
        no id in two lists.
      - Every id is a case on disk, and every reason is longer than 100 characters.
  </behavior>
  <action>
    **Baseline first.** From `src-tauri`, run the verify command's cargo test, clippy and rustfmt parts once, and the
    jest port gate once. Record the counts and the HEAD hash in the SUMMARY. Expect the figures in `<interfaces>`.
    Sibling batch items (nne, nng, nnh) may have committed meanwhile, but none of them touches gamelib-steamlib.

    **RED: record the golden expectation first (D-20).**

    1. `deltas.json`. Add three keys after the four existing ones, in this order:
       `poll_events--edge-09-forcedWindowsViaBottleCleared`, `poll_events--forcedWindowsViaBottleCleared-bridge-authoritative`,
       `poll_events--forcedWindowsViaBottleCleared-corpus`.
       - Add the comma the previous last entry now needs. Keep everything else byte for byte: the tab indent, the
         trailing newline and the four existing entries.
       - Each reason, in plain words (the three may share the text). It opens with
         `Quick 261204-nnf (todo forced-windows-clear-leaves-the-library-entry-and-renderer-stale).` It then says:
         - The TS clear wrote steam_metadata alone and pushed nothing, and the owner copied that (D-20). So a bottle or
           bridge uninstall tick whose survivor probe deferred left the renderer without a push until a later tick or a
           Refresh.
         - forcedWindowsViaBottle is not mirrored into the library entry, so the owner now pushes the entry as held
           after a clear that wrote. The entry, rev and steam_library are unchanged, and nothing is persisted.
         - The recording still shows no emit, and its oracle was deleted in Phase 89. So for every applied
           forcedWindowsViaBottleCleared step whose recorded metadata before it holds the flag exactly true, over a
           recorded entry, the replay expects the recorded emits followed by one pushGameToLibrary of the recorded
           entry before the step. The entry, the reply and the bytes of all three files are the recorded ones.
       - Edit no recording, `cases.json` or `MANIFEST.json`.

    2. `golden_poll_events.rs`. Implement the behaviour block:
       - Add `const PUSH_DELTAS: [&str; 3] = [...]` with the three ids above, after `REFUSAL_DELTAS`, with a one-line doc
         comment: a clear of a true flag over a held entry pushes the entry as held (quick 261204-nnf).
       - In `replay_case`, compute `pushes_held` next to `refused`, from `!stale`, the step's `kind`, `recorded_meta`
         and `recorded_entries` alone.
       - Capture the recorded entry before the step. When `pushes_held`:
         - append the push to `want_emits`;
         - assert the step's `entryAfter` equals that entry;
         - after the file checks, assert `rev` and `persist_writes()` are unchanged, with messages naming the step.
       - Add `pushed: bool` to `Replayed`, with a doc line.
       - In the main test, assert `replayed.pushed == PUSH_DELTAS.contains(&id.as_str())` with the message
         `"{id}: a forced-Windows clear pushes the entry exactly when deltas.json names the case as a push delta"`.
       - Extend the guard test to chain PUSH_DELTAS in both places, and assert the four lists are disjoint (the union's
         length equals the sum of their lengths).
       - Add one bullet to the module header for this rule. It must say that the before-state comes from the recording
         (the seed, then each previous step's `entryAfter` and `files.steam_metadata`), and that a case has a pushing
         step exactly when it is in `PUSH_DELTAS`.

    Code-text rule for every `.rs` file in this plan: the jest port gate scans Rust code with comments stripped and
    string literals kept. So no FORBIDDEN word may appear outside a comment, in an identifier, an assertion message or a
    string. That includes `steamPollStateEvent`, `AckReply`, `Outbox`, `macArchCheckNeeded` and `applyMacArchVerdict`.
    Write "the TS handler" or "the TS clear" instead.

    3. Run `cargo test -j 2 -p gamelib-steamlib --test golden_poll_events --no-fail-fast`. Expect exactly one failure:
       the replay, at `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits`. That leaves 9 passed, the
       guard among them. Paste the failure message into the SUMMARY.
    4. Stage exactly the two test-side paths with an explicit `git add <path> <path>`, never `-A`, `.` or `-u`. Check
       `git diff --cached --name-only`, then commit:
       `test(quick-261204-nnf): golden poll_events names the forced-Windows clears that push the entry (RED)`.

    **GREEN, in `reconcile.rs` and `sink.rs`:**

    - First re-run the mirror check from the objective:
      `grep -rn forcedWindowsViaBottle src-tauri/crates src/common --include=*.rs --include=*.ts`, with `target/`
      excluded. It must show no hit outside `gamelib-steamlib`'s `metadata.rs`, `reconcile.rs` and `tests/`, and none
      under `src/common`. If it shows the flag in an entry builder or a `GameInfo` type, stop and report: the entry
      would then need an `edit_existing` write and a persist, which this plan does not cover.
    - `reconcile.rs`:
      - Make `clear_forced_windows` return `bool`: `false` on its early return, and true exactly when
        `set_metadata_subkey` answered `Ok(true)`. Keep both log lines as they are.
      - Extend its doc comment with what the code cannot show: it answers whether it wrote, and the caller pushes the
        entry, because the flag is not in the entry (quick 261204-nnf).
      - Add `pub(crate) fn push_held(&self, app_id: &str)` in the same `impl Owner` block, next to `emit_status`. When
        `self.get(app_id)` is `Some(entry)`, it calls `self.emit("pushGameToLibrary", vec![entry.to_value()])`, and
        otherwise does nothing. Doc comment: it re-pushes the entry as held when the owner holds one; nothing in it
        changed, so `rev`, the mirror and `steam_library` are untouched.
      - Leave the `uninstall_absent` call site (791-793) as it is. Its statement drops the `bool`, which draws no
        warning because the function is not `#[must_use]`. Task 2 binds it.
    - `sink.rs`: the clear arm becomes `if self.clear_forced_windows(&app_id) { self.push_held(&app_id); }`, with a
      one-line comment: the flag is not in the entry, so the entry is pushed as held, and a deferring tick sends this
      event without an `uninstalled` one to push after it (quick 261204-nnf).
    - Run the verify command until it is green. Expected:
      - lib 39, golden_poll_events 10 (`compared 62 floor 62`), golden_write_sites 5 (the forced-windows recording
        replays unchanged, so the observe op still pushes once), dispatch 20;
      - clippy and the scoped rustfmt clean;
      - the jest port gate green;
      - deltas.json the only path under `golden/` that differs from 8e09aaf01.
    - Stage exactly `src-tauri/crates/gamelib-steamlib/src/reconcile.rs` and `src-tauri/crates/gamelib-steamlib/src/sink.rs`,
      then commit: `fix(quick-261204-nnf): a forced-Windows clear from the poll pushes the library entry as held`.

    **Rules for every commit in this plan:**
    - Never touch or stage `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs` or
      `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. Both carry the
      user's uncommitted, unrelated edits.
    - Never stage the untracked `.planning/debug/`, `.planning/quick-batches/`, `.planning/quick/261114-2gg-*` or other
      batch items' `.planning/quick/261204-*` paths.
    - To undo a file, use `git show HEAD:path > path`, not `git checkout -- path`: the latter runs `pnpm install` here.
    - Commit on the branch or worktree the orchestrator dispatched you to.
    - The Rust shutdown contract is not engaged: no production spawn, task, timer or exit work is added. The push is one
      queued effect on the calling thread.

    **Formatter check.** prettier cannot check any path in this task. The `.rs` paths report
    `"inferredParser": null`, so `prettier --check` would error rather than check them, and `deltas.json` reports
    `"ignored": true` (measured 2026-12-04). `rustfmt --check`, scoped to the Rust files written, is this task's
    formatter check. It is scoped, not `cargo fmt -p`, so the user's `boot_bounds.rs` edit never decides the result.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_write_sites --test dispatch && cargo clippy -j 2 -p gamelib-steamlib --lib --test golden_poll_events --test golden_write_sites -- -D warnings && rustfmt --check --edition 2021 crates/gamelib-steamlib/src/reconcile.rs crates/gamelib-steamlib/src/sink.rs crates/gamelib-steamlib/tests/golden_poll_events.rs && cd .. && G=src-tauri/crates/gamelib-steamlib/tests/fixtures/golden && test "$(git diff --name-only 8e09aaf01 -- $G)" = "$G/poll_events/deltas.json" && npx jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts   # EXPECT 0 failed; lib 39, golden_poll_events 10 "compared 62 floor 62", golden_write_sites 5, dispatch 20; deltas.json is the only golden path differing from 8e09aaf01; jest port gate green. No prettier check: deltas.json is prettier-ignored and the .rs paths have no prettier parser (--file-info, 2026-12-04), so the scoped rustfmt is the formatter check</automated>
  </verify>
  <done>
    - The RED failure at `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits` was seen and recorded before
      `reconcile.rs` or `sink.rs` changed.
    - The RED commit holds only `deltas.json` and `golden_poll_events.rs`. The fix commit holds only `reconcile.rs` and
      `sink.rs`.
    - All four targets pass at the counts above, clippy and the scoped rustfmt are clean, and the port gate is green.
    - Every recording and both MANIFESTs are byte-identical to 8e09aaf01.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Push the entry when the observe op defers after a clear (RED first), pin the no-entry clear, and show each pin can fail</name>
  <files>src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs, src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs, src-tauri/crates/gamelib-steamlib/src/reconcile.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs lines 1 to 70, 150 to 200 and 610 to 690
    - src-tauri/crates/gamelib-steamlib/tests/golden_poll_events.rs lines 494 to 560 (the direct-test idiom)
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs lines 783 to 812 (as left by Task 1)
  </read_first>
  <behavior>
    - The deferral pin (`golden_write_sites.rs`, RED after Task 1). Seed it from `write_sites--poll-uninstall-forced-windows-cleared`
      (`seed_of` and `seed_metadata_of`) on a fresh Mac `Fixture` per scenario. The fs is
      `ScriptedStates { states: HashMap::from([("native", AcfState::Unknown)]) }`, so the observed source reads absent
      and the survivor probe defers at the native root (always the first candidate, `reconcile.rs:799-810`). The roots
      are those of the `observe` helper, with all three set (`<HOME>/Steam`, `/fake/bottle/steamapps`,
      `/fake/bridge/steamapps`).
      - Scenario A, for each source in `[AcfSource::Bottle, AcfSource::Bridge]` with `bridge_authoritative` false:
        - the metadata flag becomes `Json::Bool(false)`;
        - after `flush`, `fx.recording.take_emits()` equals exactly
          `[("pushGameToLibrary".to_string(), vec![<entry before>.to_value()])]`;
        - `owner.get(APP)` equals the entry before;
        - the reply's `rev` equals `rev` before, and its `entry` is the entry before;
        - `persist_writes()` is unchanged and the `steam_library` text is byte-identical to before;
        - one log line contains `deferring`.
      - Scenario B: the same seed with the metadata flag `false`. No emits, and the `steam_metadata` text is unchanged.
      - Scenario C: the metadata seeded with the flag `true` and an empty library. The flag becomes `false`, there are no
        emits, and `owner.get(APP)` is `None`.
    - The no-entry pin (`golden_poll_events.rs`, passes when written after Task 1). On a fresh Mac `Fixture` with an empty
      library (`fx.seed(&[], Some(PINNED_NOW_MS))`) and metadata `"1000"` -> `{"art_cover":"","art_square":"","extra":{"reqs":[]},"forcedWindowsViaBottle":true}`,
      apply `StateEvent::ForcedWindowsViaBottleCleared { app_id: "1000".into() }` through `owner.apply(...).await`:
      - the flag is `false`;
      - no emits and no frames;
      - `rev` is unchanged and `owner.get("1000")` is `None`.
      - A second identical apply leaves the `steam_metadata` text byte-identical and emits nothing.
  </behavior>
  <action>
    **RED.**
    1. In `golden_write_sites.rs`, add `#[tokio::test] async fn a_deferred_observation_pushes_the_entry_after_the_forced_windows_clear()`
       next to the existing forced-windows test, implementing the deferral pin, with a one-line doc comment naming quick
       261204-nnf. `AcfState` is already imported. Use `fx.recording` for the emits and logs, as
       `golden_poll_events.rs` does.
    2. In `golden_poll_events.rs`, add `#[tokio::test] async fn a_forced_windows_clear_for_an_app_the_library_does_not_hold_pushes_nothing()`
       after `an_event_for_an_app_the_library_does_not_hold_changes_nothing`, implementing the no-entry pin, with a
       one-line doc comment naming quick 261204-nnf.
    3. Follow Task 1's code-text rule in both files.
    4. Run `cargo test -j 2 -p gamelib-steamlib --test golden_write_sites --test golden_poll_events --no-fail-fast`.
       Expect exactly one failure: the deferral pin, at scenario A's emits assertion for `Bottle`. That leaves
       golden_write_sites 5 passed and golden_poll_events 11 passed. Paste the failure message into the SUMMARY.
    5. Stage exactly the two test files by explicit path, check `git diff --cached --name-only`, and commit:
       `test(quick-261204-nnf): a deferred uninstall observation after a forced-Windows clear pushes the entry (RED)`.

    **GREEN.**
    6. In `reconcile.rs`, replace the `if matches!(source, AcfSource::Bottle | AcfSource::Bridge) { ... }` block at the
       top of `uninstall_absent` with
       `let cleared = matches!(source, AcfSource::Bottle | AcfSource::Bridge) && self.clear_forced_windows(app_id);`.
       The clear still runs before the survivor probe, and only for a bottle or bridge source. In the survivor probe's
       `AcfState::Unknown` arm, after the log line and before `return self.unchanged(app_id);`, add
       `if cleared { self.push_held(app_id); }`.
       - Comment: the uninstall edit that would push the entry is deferred to a later tick, so the clear's push goes out
         here, and every other arm's edit pushes the entry itself (quick 261204-nnf).
       - Extend `uninstall_observe_with`'s doc comment by one sentence: after the clear, the entry is pushed, either by
         the uninstall's own edit or, when the survivor probe defers, as held.
    7. Run the verify command until it is green. Expect lib 39, golden_write_sites 6, golden_poll_events 11
       (`compared 62 floor 62`) and dispatch 20, with the 11 recorded uninstall cases unchanged.
    8. Stage exactly `src-tauri/crates/gamelib-steamlib/src/reconcile.rs` and commit:
       `fix(quick-261204-nnf): a deferred uninstall observation pushes the entry after a forced-Windows clear`.

    **Mutations, in a scratch copy, never `git checkout`.** For each one: copy the file to your session scratchpad, apply
    the mutation, run the named target with `--no-fail-fast`, record each failing test and its message in the SUMMARY,
    restore from the scratchpad copy, and confirm `git diff --quiet -- <file>` exits 0. Each one is required to fail.
    - M1 (`sink.rs`): call `self.clear_forced_windows(&app_id);` and drop the push. Run `--test golden_poll_events`.
      Expect the replay to fail at `poll_events--edge-09-forcedWindowsViaBottleCleared: step 0: emits`.
    - M2 (`sink.rs`): push whatever the clear answered: call `self.clear_forced_windows(&app_id);` then
      `self.push_held(&app_id);`. Run `--test golden_poll_events`. Expect the replay to fail at
      `poll_events--forcedWindowsViaBottleCleared-flag-false: step 0: emits`.
    - M3 (`reconcile.rs`): delete the deferral push. Run `--test golden_write_sites`. Expect the deferral pin to fail.
    - M4 (`reconcile.rs`): push after every clear, by adding `if cleared { self.push_held(app_id); }` straight after the
      `let cleared = ...` line (keeping the deferral push). Run `--test golden_write_sites`. Expect the uninstall replay to
      fail on `write_sites--poll-uninstall-forced-windows-cleared`'s events. That shows the recording pins one push in
      the non-deferral path.

    9. Re-run the verify command green.

    Formatter check: all three paths are `.rs` with no prettier parser (`--file-info`, 2026-12-04), so scoped
    `rustfmt --check` over the files written is the formatter check, not `prettier --check`.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib/src-tauri && cargo test -j 2 -p gamelib-steamlib --lib --test golden_write_sites --test golden_poll_events --test dispatch && cargo clippy -j 2 -p gamelib-steamlib --lib --test golden_write_sites --test golden_poll_events -- -D warnings && rustfmt --check --edition 2021 crates/gamelib-steamlib/src/reconcile.rs crates/gamelib-steamlib/tests/golden_write_sites.rs crates/gamelib-steamlib/tests/golden_poll_events.rs && git -C .. diff --quiet -- src-tauri/crates/gamelib-steamlib/src && cd .. && npx jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts   # EXPECT lib 39, golden_write_sites 6, golden_poll_events 11 "compared 62 floor 62", dispatch 20; clippy and rustfmt clean; src/ restored after all four mutations (diff --quiet exits 0); jest port gate green. No prettier check: .rs paths have no prettier parser (--file-info, 2026-12-04)</automated>
  </verify>
  <done>
    - The deferral pin failed RED before the `reconcile.rs` change, and the failure is recorded.
    - The test commit holds only `golden_write_sites.rs` and `golden_poll_events.rs`. The fix commit holds only
      `reconcile.rs`.
    - M1 to M4 each failed as named, their failures are recorded, and `src/` is byte-identical to the Task 2 fix commit.
  </done>
</task>

<task type="auto">
  <name>Task 3: Close the todo with its Resolution and file the bridge-route row refetch</name>
  <files>.planning/todos/completed/2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md, .planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md</files>
  <action>
    1. `git mv` the todo from `.planning/todos/pending/` to `.planning/todos/completed/` under the same file name. Keep
       its frontmatter and body as they are. Append `## Resolution (<execution date>)` (2026-12-04 when planned), in the
       shape and tone of the completed `2026-11-29-mac-arch-32-verdict-overwrites-an-already-verified-64.md`. It states:
       - It was closed by quick 261204-nnf, with the four commit hashes (two RED, two fix).
       - The flag is not mirrored into the library entry (the grep, and where the renderer reads it: only through
         `getSteamBridgeRoute`), so nothing is persisted. The push is the entry as held, and `rev`, the mirror and
         `steam_library` are unchanged.
       - The fix:
         - `clear_forced_windows` answers whether it wrote, and `push_held` re-pushes the entry.
         - The poll sink pushes after every clear that wrote, because a deferring tick sends the clear with no
           `uninstalled` event behind it.
         - The observe op pushes only on its deferral return, because its other arms' uninstall edit already pushes the
           entry. `metadata.rs` is unchanged although the todo named it.
       - The golden:
         - The five recordings are untouched.
         - The changed expectation is three named push deltas in `golden/poll_events/deltas.json`, recorded RED before
           the fix, with the RED message.
         - `-flag-false`, `-no-metadata-entry` and all 11 write_sites uninstall recordings replay unchanged.
       - The pins: the deferral pin (RED message), the no-entry pin, and M1 to M4 with their results.
       - The TS-twin decision: `clearForcedWindowsViaBottle` has no production caller, and no TS file changed.
       - What remains: the route-row todo below, by file name, or the reason it was not filed.
    2. Confirm the renderer claim before filing:
       - Read `src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx` (the `getSteamBridgeRoute` effect and its
         dependency array).
       - Read its mount at `src/frontend/screens/Game/GamePage/index.tsx` (around line 748, inside the `extra`
         `TabPanel`).
       - Grep `src/frontend` for any other `getSteamBridgeRoute` caller on the game page.
       - If a library push or an install-state change already refetches or remounts the row, do not file. Say why in the
         SUMMARY and in the Resolution.
    3. Otherwise create `.planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md`.
       - Frontmatter, in this order: `created` (ISO timestamp), `title`, `area: ui`, `severity: minor`, `platform: any`,
         `ready: code`, `files` (`src/frontend/screens/Game/GamePage/components/AppleWikiInfo.tsx` and
         `src/backend/storeManagers/steam/bridgeRouteVerdict.ts`), and `found_by: 'quick 261204-nnf planning'`.
       - The three triage values are bare, lowercase and exact.
       - Body sections, matching the neighbouring todos:
         - `## Problem`. The game page's bridge-route row fetches `getSteamBridgeRoute` once per
           `[gameInfo.runner, gameInfo.app_name]`. A `pushGameToLibrary` for the same app changes neither: the forced
           Windows clear's push (quick 261204-nnf), or an uninstall's. So the row's route, reason
           (`user-forced-bottle`) and `installedIn` stay as fetched while the tab is open. The verdict reads the forced
           flag (`bridgeRouteVerdict.ts:71`) and the install state, both of which an uninstall changes.
         - `## Fix`. Refetch when the pushed entry's install state changes, for example by adding
           `gameInfo.is_installed` and the install platform to the effect's dependencies. Keep the cancel guard, and add
           a jest test that a push flipping `is_installed` refetches.
    4. Both paths are under `.planning`, which prettier ignores (`--file-info` reports `"ignored": true`), so this task
       has no prettier check. Match the wrap and tone of the neighbouring todos by hand. `pending/` is gated by the
       frontmatter check, and `completed/` is exempt.
    5. Commit with exactly the moved todo and, when filed, the new todo staged. The rename shows as the pending deletion
       plus the completed addition. Message:
       `docs(quick-261204-nnf): close the forced-Windows clear push todo; file the route-row refetch todo`.
       - Do not touch `STATE.md`, `ROADMAP.md` or `BATCH.json`.
       - Stage no path outside this task's three.
  </action>
  <verify>
    <automated>cd /c/Users/grays/Projects/GameLib && F=2026-11-29-forced-windows-clear-leaves-the-library-entry-and-renderer-stale.md && N=.planning/todos/pending/2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md && test ! -e .planning/todos/pending/$F && grep -q '^## Resolution (' .planning/todos/completed/$F && { test ! -e $N || grep -q '^ready: code$' $N; } && pnpm -s planning-gates && L=$(git log --format= --name-only --grep='261204-nnf' 8e09aaf01..HEAD) && test -n "$L" && ! printf '%s\n' "$L" | grep -Eq 'boot_bounds|steamLoginPollLifecycle'   # EXPECT exit 0 (the git log list is captured before the grep, and an empty list fails, so a broken git cannot read as clean); no prettier check: both todo paths are under .planning and prettier-ignored</automated>
  </verify>
  <done>
    - The todo is in `completed/` with its Resolution, and `pending/` no longer holds it.
    - The route-row todo is filed with the three triage keys, or the SUMMARY and the Resolution say why it was not.
    - The planning gates pass.
    - None of this plan's five commits names either of the user's dirty files.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam manifests on disk (ACF under the bottle/bridge/native roots) -> steampoll -> `StateEvent` -> the owner's sink | A confirmed-absent bottle or bridge manifest becomes a `steam_metadata` write and now a renderer push. This plan changes only what follows a clear that wrote, not how a manifest is read or when a clear fires |
| sidecar RPC (`steamlib_uninstall_observe`) -> the owner | The TS-side caller reaches `uninstall_absent`. The wire args and their validation are unchanged, and so is the reply |
| owner -> renderer (`pushGameToLibrary`) | The push carries the entry the owner already holds and has already pushed before. No new field crosses |

## STRIDE Threat Register (ASVS level 1, block on high)

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261204-nnf-01 | Tampering | `clear_forced_windows` callers: the renderer keeps a pre-clear view after a deferring tick, because nothing pushes after the metadata write | low | mitigate | The sink pushes the entry as held after every clear that wrote, and the observe op pushes on its deferral return. The golden push deltas (RED first) and the deferral pin assert it |
| T-261204-nnf-02 | Tampering | A push is mistaken for a change: the entry, `rev`, the mirror or `steam_library` move although the flag is not in the entry | low | mitigate | `push_held` only reads `self.get` and queues an emit. The replay asserts `rev`, `persist_writes()` and all three files' bytes unchanged on every push-delta step, and the deferral pin does the same |
| T-261204-nnf-03 | Denial of service | Push churn: a push on every clear, or a double push in the observe op | low | mitigate | A clear writes only when the flag is exactly `true` (one-shot per forced install), so there is at most one extra push per bottle or bridge uninstall. The observe op does not push outside its deferral return. M2 and M4 show the recordings catch either regression |
| T-261204-nnf-04 | Information disclosure | The push sends the renderer data it should not see | low | accept | The pushed value is the library entry the renderer already holds (no metadata key, no path beyond the entry's own `install`), through the existing channel |
| T-261204-nnf-05 | Spoofing | A clear for an app the library does not hold fabricates an entry in the renderer | low | mitigate | `push_held` pushes only a held entry. The no-entry pin and deferral scenario C assert no emit and no entry |
| T-261204-nnf-06 | Tampering | The game page's bridge-route row keeps a stale route, reason or `installedIn` after a push | low | transfer | A renderer change outside this item. It is filed as `2026-12-04-game-page-bridge-route-row-does-not-refetch-after-a-library-push.md` with `ready: code`, once confirmed |
| T-261204-nnf-SC | Tampering | npm/pip/cargo installs | high | mitigate | Nothing is installed. `package.json`, `pnpm-lock.yaml` and `Cargo.lock` do not change |
</threat_model>

<verification>
- Whole crate, once at the end, from `src-tauri`: `cargo test -j 2 -p gamelib-steamlib --no-fail-fast`.
  - Run it once more before Task 1's first edit and record that baseline total. Expect the baseline plus two at the
    end (Task 2's two new tests; Task 1 adds no test function).
  - This run compiles the user's uncommitted `boot_bounds.rs` edit. If that target fails, compare with a baseline run,
    record it in the SUMMARY, and do not touch it.
- `gamelib-steampoll` is unchanged, and the shell crate calls neither changed function, so neither needs a run.
- `git log --grep=261204-nnf 8e09aaf01..HEAD --name-only` lists only this plan's `files_modified` and `files_deleted`
  paths, across five commits, each staged by explicit path.
- `git diff --name-only 8e09aaf01..HEAD -- src/` is empty, so no TS file changed.
- Run `graphify update .` after the last code commit. Its output is gitignored. If the harness backgrounds it, say so.
- Not claimed: no live run on a Mac. A bottle uninstall whose survivor read fails cannot be produced on demand. The
  golden push deltas, the deferral pin, the no-entry pin and the four mutations are the evidence. The renderer's
  route row is not changed by this plan (T-261204-nnf-06).
</verification>

<success_criteria>
- After a clear that wrote, the renderer gets the entry pushed as held from the poll path, and from the observe op when
  it defers. No other path gains a push.
- The entry, `rev`, the mirror and `steam_library` are unchanged by the push, and nothing is persisted, because the
  flag is not in the entry.
- The recordings are byte-identical, and the one changed expectation is three named push deltas with their reasons,
  committed RED before the fix.
- No TS file, `metadata.rs` or `boot_bounds.rs` changes.
- The todo is in `completed/` with a Resolution, and the route-row refetch is filed (or the reason it is not is
  recorded).
</success_criteria>

<output>
Create `.planning/quick/261204-nnf-fix-todo-planning-todos-pending-2026-11-29-forced-windows-cl/261204-nnf-SUMMARY.md` when
done. Record:
- the baseline counts and the HEAD hash at start;
- both RED failure messages;
- the post-fix counts, including `compared 62 floor 62` and the whole-crate total;
- M1 to M4's failures;
- the five commit hashes;
- the mirror grep result;
- the statements that no TS file and no `metadata.rs` changed.
</output>
