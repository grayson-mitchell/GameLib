---
phase: quick-261203-qap
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamlib/src/reconcile.rs
  - src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs
  - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json
  - src/backend/storeManagers/steam/library/uninstallPolling.ts
  - .planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md
  - .planning/todos/completed/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md
  - .planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
  - .planning/todos/completed/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
  - .planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md
  - .planning/todos/completed/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md
files_deleted:
  - .planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md
  - .planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
  - .planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md
autonomous: true
requirements: ["quick:261203-qap"]

estimate:
  tokens: 100000
  raw_tokens: 100000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "Todo (b): a confirmed-absent uninstall observation (`Owner::uninstall_observe`) for an app the owner holds no entry for, with no surviving copy, sends `gameStatusUpdate` `done` and no notification. It writes nothing and fabricates no entry"
    - "Todo (a): a surviving copy on another root sends `gameStatusUpdate` `done` and the `gamelib:steam.uninstall.copySurvives` notice whether or not the owner holds an entry. It never sends `notify.uninstalled` then. With no entry the notice body (key, default, removed and survivor labels) equals the body the same recorded case sends with its entry, the title is empty, and nothing is written or fabricated"
    - "Todo (c): a surviving copy whose SizeOnDisk is not a number re-points the entry at that copy with `install_size` `0 B` (coerced as `size_on_disk_bytes` coerces it). The owner pushes the entry, sends `done` and the copy-survives notice, and writes the library once. It no longer returns unchanged with a log line"
    - "All 24 recorded `write_sites` cases and `MANIFEST.json` stay byte for byte as recorded. The two cases whose effects change (`write_sites--poll-uninstall-native-no-entry`, `write_sites--poll-uninstall-size-not-numeric`) and the entry-less survivor rule (`uninstall-survivor-without-an-entry`) are named in `write_sites/deltas.json`. Every other case replays exactly as before"
    - "Each delta's expectation comes from a recording: the no-entry case from its own events, the size case from `write_sites--poll-uninstall-native-survivor` (which differs only in SizeOnDisk) and from the `0 B` that `poll_events--edge-03-installed-non-numeric-size-64-char-buildid` recorded, and the entry-less survivor rule from the three recorded `*-survivor` cases. No expectation is hand-written"
    - "The three todos are in `.planning/todos/completed/`, each with a `## Resolution (2026-12-03)` section"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamlib/src/reconcile.rs"
      provides: "`uninstall_absent`: a survivor arm that sends the notice with or without an entry and coerces the size; a no-entry, no-survivor arm that sends the status alone"
      contains: "261203-qap"
    - path: "src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs"
      provides: "the delta replay of the two changed cases, the derived entry-less survivor test and the guard test over deltas.json"
      contains: "uninstall-survivor-without-an-entry"
    - path: "src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json"
      provides: "the three documented differences from the recorded TypeScript"
      contains: "write_sites--poll-uninstall-size-not-numeric"
    - path: "src/backend/storeManagers/steam/library/uninstallPolling.ts"
      provides: "the `pollUninstallOnce` doc comment, describing what the owner now announces"
      contains: "261203-qap"
  key_links:
    - from: "Owner::uninstall_absent (reconcile.rs)"
      to: "Owner::edit_existing (owner.rs)"
      via: "the status and the notice passed as `extra` effects, which go out even when no entry is held, while the edit applies only to a held entry"
      pattern: "gamelib:steam.uninstall.copySurvives"
    - from: "golden_write_sites.rs replay"
      to: "tests/fixtures/golden/write_sites/deltas.json"
      via: "`delta_ids(\"write_sites\")`, pinned by the guard test to the replay's own delta list"
      pattern: "delta_ids\\(\"write_sites\"\\)"
    - from: "pollUninstallOnce (uninstallPolling.ts)"
      to: "steamlib_uninstall_observe -> Owner::uninstall_observe"
      via: "`steamlibUninstallObserve` (mirror/libraryShims.ts), unchanged"
      pattern: "steamlibUninstallObserve"
---

<objective>
Fix the three Steam uninstall announcements that `Owner::uninstall_observe` copied from the TS `pollUninstallOnce` for
parity in Phase 89 (D-20 copied each quirk and filed a todo; this task fixes them). Then close the three todos:

- **(b)** `.planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md`.
  An absent manifest on every root, with no library entry, sends the `done` status and **no toast**.
- **(a)** `.planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md`.
  A surviving copy with no library entry sends the **copy-survives notice**, with the same removed and survivor labels as with
  an entry, and never "Game Uninstalled".
- **(c)** `.planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md`.
  A surviving copy whose SizeOnDisk is not a number is coerced as `size_on_disk_bytes` coerces it. The entry re-points at
  that copy with `install_size` `0 B`, and the push, `done` and the notice go out.

Where the work lives. All three branches are in `uninstall_absent` in
`src-tauri/crates/gamelib-steamlib/src/reconcile.rs`. The TS `pollUninstallOnce` in
`src/backend/storeManagers/steam/library/uninstallPolling.ts` holds no branch any more. Since Phase 89 it only awaits
`steamlibUninstallObserve`, so its part of this fix is its doc comment, which today describes the old announcements. Leave
`gamelib-steampoll` alone. Its loop takes the notice title from the poll's cached title (set from the entry when the
uninstall started), so the empty-title toast does not arise there, and none of the three todos names it.

How "record a golden case first" is honoured. The item and todos (a) and (b) ask for this. The `write_sites` recorder,
`src/backend/__tests__/oracle/steamLibWriteSites.oracle.test.ts`, was deleted in 89-19, and
`src/backend/__tests__/steamLibPortComplete.test.ts` pins that deletion. The TS branches it recorded no longer exist, so
nothing can record a new TS case, and a case file written by hand would pass Rust's output off as the TS's. The plan
therefore follows the house pattern of quick 261203-chy (`reconcile/deltas.json`, `boot-clears-an-unbacked-resume-marker`:
"No recorded case has such a marker") and 261203-nwy (`redeem/deltas.json`):

- the recordings and `MANIFEST.json` are never edited;
- each new expectation is derived in the Rust replay from existing recordings and written as a failing test **before** the
  fix (the RED step stands in for "recorded first");
- each difference is named in a new `tests/fixtures/golden/write_sites/deltas.json`.

For (b) the case exists already (`write_sites--poll-uninstall-native-no-entry`, recorded in 89-04), so it is a golden update
with a delta. For (c) the case exists (`write_sites--poll-uninstall-size-not-numeric`) and is a golden update with a delta.
For (a) no case exists, so the replay derives one from each of the three recorded survivor cases, with the library emptied,
and the rule is named as a delta.

Purpose: an uninstall that leaves another copy installed says so, and does not claim the game is gone. An uninstall of
something the library does not hold no longer shows an untitled "Game Uninstalled". A corrupt SizeOnDisk no longer wedges
the poll until its cap with a stale badge and no feedback.
Output: one reconcile change, three replay tests, one new deltas file, one TS doc comment, three closed todos.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md
@.planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md
@.planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md
@src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs

Facts measured while planning (2026-12-03):

- `uninstall_absent` is at reconcile.rs:781-874. Its final `match (survivor, existing)` has two arms:
  - `(Some(..), Some(_))`: the not-a-number early return at :833-839, then the copy-survives notice and `write_installed`;
  - `_`: `notify.uninstalled` and `write_cleared`.
  The doc comment at :746-753 describes the copied quirk. `title` is `""` when no entry is held (:830).
- `Owner::edit_existing` (owner.rs:550, via `edit_existing_when` :567-621) applies `edit` only to a held entry. For an absent
  entry it returns `OpReply { entry: None }`, but it still queues `extra` (`st.effects.extend(extra)` at :616). That is why
  today's entry-less arm sends the status and the toast, and why the fixed arms can keep the same call shape.
- `install_object` (groups.rs:99) already formats `install_size` through `size_on_disk_bytes` (groups.rs:91). That function
  returns 0 for a value that is not finite or not a number, so once the early return is gone a non-numeric size becomes
  `0 B` with no new code.
- Recorded cases. `write_sites/` holds 24 cases (`MANIFEST.json`: count 24, floor 24), 11 of them `poll-uninstall-*`, and
  there is no `deltas.json` yet.
  - `write_sites--poll-uninstall-native-survivor` is identical to `...-size-not-numeric` except that `acf.bottle.sizeOnDisk`
    is `"2097152"` (recorded `install_size` `2 MiB`).
  - `poll_events--edge-03-installed-non-numeric-size-64-char-buildid` recorded `steps[0].entryAfter.install.install_size` =
    `"0 B"` for SizeOnDisk `"not-a-number"` (the TS handler path).
  - Only `...-size-not-numeric` has a `reply.threw`.
- Delta-file style in this crate (`reconcile/`, `persist/`, `resume/`, `session/deltas.json`):
  - tab-indented, one key per line, trailing newline;
  - a key is either a case id or a named rule;
  - each reason opens with the quick id and todo slug, says what the TS did and what the Rust does, and says where the
    replay's expectation comes from.
- Guard-test patterns:
  - `the_recorded_deltas_are_the_ones_the_replays_account_for` (golden_reconcile.rs:934-976) pins the key set, the length
    of each reason, and that a rule's reason names the case ids it covers;
  - `library_text_after(step, games)` (tests/common/mod.rs:559) builds the expected library bytes from a recorded file.
- `gamelib_steampoll::host::Notification` and `NotifyText` derive `Clone` and `PartialEq`. The `Timeline` host
  (tests/common/mod.rs:350-417) records a notification as its title and its body key only, without params.
- Prettier, measured with `--file-info` under prettier 3.7.4:
  - `uninstallPolling.ts`: `"ignored": false`, typescript;
  - `reconcile.rs` and `golden_write_sites.rs`: `"ignored": false`, `"inferredParser": null`. Prettier has no Rust
    parser, so `cargo fmt` is their formatter;
  - `write_sites/deltas.json` and everything under `.planning/`: `"ignored": true`. A prettier check over them proves
    nothing, so it is left out on purpose.
- Working tree. `git status` lists `src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs` and `boot_bounds.rs` as
  modified, but both are stat-only: `git hash-object` equals the HEAD blob (golden_write_sites.rs is `e05c788f`). This plan
  edits `golden_write_sites.rs`; it must not touch `boot_bounds.rs` or
  `src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`. The untracked
  `.planning/debug/*`, `.planning/quick-batches/261203-qao/` and `.planning/quick/261114-2gg-*` are not this plan's.
  Stage every commit by explicit path (`git add <path> ...`), never `git add -A` or `git add .`, and check
  `git diff --cached --name-only` before each commit.
- Windows: run cargo with `-j 2`. Jest suites can be red locally before any edit (CI is ubuntu-only), so take a baseline
  first and judge a suite by "no new failure".
- End each commit message with the Co-Authored-By trailer from your attribution reminder. Use plain `git commit`
  (`gsd query commit` adds no trailer). Do not edit `.planning/STATE.md`: the quick-batch run records this item.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: An entry-less confirmed uninstall sends its status and no toast (owner, replay and delta file, end to end)</name>
  <files>src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/src/reconcile.rs lines 735-875 (`uninstall_observe`, `uninstall_observe_with`, `uninstall_absent`)
    - src-tauri/crates/gamelib-steamlib/src/owner.rs lines 550-621 (`edit_existing`, `edit_existing_when`: `extra` is queued with or without an entry)
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs lines 201-245 (`slice_cases`, `manifest`, `delta_ids`) and 474-485 (`golden_events`)
    - src-tauri/crates/gamelib-steamlib/tests/golden_reconcile.rs lines 934-976 (the guard-test pattern)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/reconcile/deltas.json (reason style, tab indentation)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/write_sites--poll-uninstall-native-no-entry.json
  </read_first>
  <behavior>
    - The `write_sites--poll-uninstall-native-no-entry` replay expects the recorded events with their one `notification:show` removed, which leaves only `gameStatusUpdate` `{appName: "1000", runner: "steam", status: "done"}`. Before removing it, the test asserts that the recorded list held exactly one `notification:show`, with title `""` and body `notify.uninstalled`, so the delta cannot pass vacuously. The entry (null), the bytes of all three files and the write counts are compared exactly as recorded
    - The guard test `the_documented_deltas_are_exactly_those_this_replay_treats_differently` checks:
      - `delta_ids("write_sites")` equals the replay's own delta list. At the end of this task the list is the single key `write_sites--poll-uninstall-native-no-entry`;
      - every key that starts with `write_sites--` is an existing case, and no other key is a case id;
      - each reason is longer than 150 characters, contains `261203-qap`, and contains no `/Users/` and no `C:\\Users`
    - The other 10 poll-uninstall cases, the 6 install-group cases and `a_confirmed_absent_bottle_clears_the_forced_windows_flag_and_nothing_else` pass unchanged. The report line still reads `golden write_sites(uninstall): compared 11`
  </behavior>
  <action>
**Step 0.** Confirm that `git hash-object src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs` equals
`git rev-parse HEAD:src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs`. If it does not, someone else's edit is in
that file: stop and report. Then take the baselines and record them for the SUMMARY:

- `cd src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_write_sites` (expect 3 passed);
- the whole crate, `cd src-tauri && cargo test -j 2 -p gamelib-steamlib`. Sum the passed counts of every `test result` line;
- `cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlib --all-targets --message-format=short`. Count the warning
  lines whose path is under `gamelib-steamlib`.

**RED, per todo (b).** In `golden_write_sites.rs`:

1. Add a module-level delta list: a const array of the deltas.json keys this replay accounts for. It holds only
   `write_sites--poll-uninstall-native-no-entry` for now; Task 2 adds the other two.
2. In `golden_write_sites_uninstall_cases_replay_entry_pushes_notifications_and_bytes`, give that id its own expected
   events: `golden_events(step)` with its `notification:show` events removed, after asserting that the recorded list held
   exactly one, titled `""` with body `notify.uninstalled`. Compare the entry, the bytes and the write counts exactly as
   now. Keep `compared == 11`.
3. Add the guard test named in `<behavior>`, modelled on golden_reconcile.rs:934-976. Read the reasons with `parse_file`
   on `golden_dir("write_sites").join("deltas.json")`.
4. Extend the module doc (lines 1-11) by one paragraph:
   - a case or rule named in `deltas.json` is a deliberate fix of a TS quirk (quick 261203-qap);
   - its expectation is derived from the recordings, never written by hand;
   - the recordings stay as the TypeScript wrote them;
   - the recorder `steamLibWriteSites.oracle.test.ts` was deleted in 89-19, so no case is ever re-recorded, and
     `deltas.json` is the record.

Run `cd src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_write_sites`. It must fail in two places, and you
record both lines for the SUMMARY:

- the guard test, because `deltas.json` does not exist and `delta_ids` returns the empty set;
- the uninstall replay, at `write_sites--poll-uninstall-native-no-entry: pushes, status and notification in order`.

Run `cd src-tauri && cargo fmt -p gamelib-steamlib`, then commit only `golden_write_sites.rs` as
`test(quick-261203-qap): an entry-less confirmed uninstall expects its status and no toast (RED)`.

**GREEN, per todo (b).** In `uninstall_absent`, split today's catch-all arm in two:

- `(None, Some(_))` keeps the full-uninstall effects exactly as today: status `done`, then the `notify.uninstalled`
  notice, with `write_cleared`.
- `(None, None)` makes the same `edit_existing(app_id, PersistClass::Coalesced, ..., write_cleared)` call with only
  `status_effect(app_id, "done")` as its effects. The status still goes out through the same effect queue, in the same
  order as before. There is no notification, because there is no entry to name. The edit applies to nothing, so nothing is
  written or fabricated. Keeping `write_cleared` keeps today's behaviour if a Refresh races an entry in between.

Change the arm comment to say this. Name quick 261203-qap and todo (b) in it.

Create `src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json` in the crate's delta style (see
`<context>`) with one key, `write_sites--poll-uninstall-native-no-entry`. Its reason, in plain sentences, says:

- quick 261203-qap and the todo slug;
- the TS `pollUninstallOnce` sent `gameStatusUpdate` `done` and the `notify.uninstalled` toast, titled with an empty
  string, for an app the library does not hold;
- the owner sends the status alone. Every root was confirmed absent and there is no entry to name or flip; this arises
  only from a race with a Refresh;
- the replay expects the recorded events minus their one `notification:show`. It asserts that the recording held exactly
  that one, so the delta is not vacuous. The entry and the file bytes are the recorded ones;
- never re-recorded: the oracle was retired in 89-19.

Run the `<verify>` commands, then commit `reconcile.rs` and `deltas.json` as
`fix(quick-261203-qap): a confirmed Steam uninstall of an app with no library entry sends no toast`.
  </action>
  <verify>
    <automated>set -o pipefail; cd src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_write_sites 2>&1 | grep -E "golden write_sites\(uninstall\): compared|test result"   # EXPECT exit 0, "golden write_sites(uninstall): compared 11" and "test result: ok. 4 passed; 0 failed"</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlib --check   # EXPECT exit 0. The formatter for the two Rust files: prettier has no Rust parser, and deltas.json is prettier-ignored (both measured), so this task carries no prettier check</automated>
    <automated>node -e "const k=Object.keys(require('./src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json'));if(k.join()!=='write_sites--poll-uninstall-native-no-entry')process.exit(1)"   # EXPECT exit 0</automated>
    <automated>a=$(git log -1 --format=%s) && b=$(git log -1 --skip=1 --format=%s) && printf '%s\n' "$a" | grep -q '^fix(quick-261203-qap)' && printf '%s\n' "$b" | grep -q '^test(quick-261203-qap).*(RED)$'   # EXPECT exit 0: the fix commit sits on the RED test commit</automated>
  </verify>
  <done>An entry-less, survivor-less confirmed uninstall sends `done` and no toast. The recorded case replays as a delta whose expectation comes from its own recording, and the guard test ties `deltas.json` to the replay. Every other write_sites case passes unchanged, and the RED commit and the fix commit are made.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: A surviving copy is announced with or without an entry, and a non-numeric survivor size reads as 0 B</name>
  <files>src-tauri/crates/gamelib-steamlib/src/reconcile.rs, src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs, src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json</files>
  <read_first>
    - src-tauri/crates/gamelib-steamlib/src/groups.rs lines 66-115 (`size_on_disk_bytes`, `install_object`)
    - src-tauri/crates/gamelib-steamlib/tests/common/mod.rs lines 350-417 (`Timeline`, the `OwnerHost` impl to delegate to) and 554-613 (`library_text_after`, `Counts`, `counting_host`)
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/write_sites--poll-uninstall-native-survivor.json and write_sites--poll-uninstall-size-not-numeric.json
    - src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/poll_events/poll_events--edge-03-installed-non-numeric-size-64-char-buildid.json (`steps[0].entryAfter.install.install_size`)
  </read_first>
  <behavior>
    - New test `a_surviving_copy_without_an_entry_sends_the_copy_survives_notice_and_writes_nothing`. It runs once for each of `write_sites--poll-uninstall-native-survivor`, `...-bottle-survivor` and `...-bridge-survivor`, using the case's scripted states, source, roots and `syncedAt`, but seeding an empty library. It expects:
      - `owner.get("1000")` is `None`;
      - the events are the recorded `golden_events` with the `pushGameToLibrary` removed and the `notification:show` title set to `""`, so `gameStatusUpdate` `done` comes first and then body `gamelib:steam.uninstall.copySurvives`. It first asserts that the recording held exactly one push and one copy-survives notification;
      - no event has body `notify.uninstalled`;
      - all three store files are byte-identical to their text before the op, with 0 writes to each through `counting_host`;
      - the full `Notification` body (key, default and the `removed` and `survivor` params) equals the body the same case sends when replayed with its recorded seed (with the entry), and both labels are non-empty strings. The test captures both through a test-local `OwnerHost` that forwards every call to a `Timeline` and also keeps each whole `Notification`
    - `write_sites--poll-uninstall-size-not-numeric` replays as a delta derived from `write_sites--poll-uninstall-native-survivor`. The test first asserts that the two cases have equal seeds and that their inputs are equal except for `acf.bottle.sizeOnDisk`. Then:
      - the expected entry is native-survivor's recorded `entryAfter` with `install.install_size` set to the value read from `poll_events--edge-03-installed-non-numeric-size-64-char-buildid` `steps[0].entryAfter.install.install_size`. The test asserts that this value is `"0 B"` and that the recorded native-survivor value is not;
      - the expected events are native-survivor's recorded events, with the same replacement in the `pushGameToLibrary` argument;
      - the expected `steam_library` digest is `sha256_hex(&library_text_after(size_step, &[expected_entry]))`;
      - the expected `steam_library` write count is `ts_value_writes(native_survivor_step, "store_cache/steam_library").min(1)`, which is 1; `steam_sync` and `steam_metadata` are unchanged with 0 writes;
      - no log line contains `not a number`
    - The `threw` one-log-line assertion goes. A check takes its place: no recorded case other than `write_sites--poll-uninstall-size-not-numeric` has a `reply.threw`, so removing the block hides nothing
    - The guard test's list becomes `uninstall-survivor-without-an-entry`, `write_sites--poll-uninstall-native-no-entry` and `write_sites--poll-uninstall-size-not-numeric`. It also asserts that the `uninstall-survivor-without-an-entry` reason names exactly the three survivor case ids it derives from, and that this key is not a case id
  </behavior>
  <action>
**RED, per todos (a) and (c).** In `golden_write_sites.rs`:

- add the derived entry-less survivor test and the size-not-numeric delta branch described in `<behavior>`;
- replace the `threw` block;
- add the two keys to the delta list.

In the test-local host, implement `OwnerHost` by delegating every method to an inner `Arc<Timeline>` (including
`host_platform` and `log`), and push a clone of each `Notification` into its own `Mutex<Vec<_>>`.

Set nested keys on the parsed `Json` with `gamelib_store::json::Obj::insert_js`, which replaces a key in place. Set them on
the `serde_json::Value` events by indexing. Do not do a text replace over the serialized JSON.

Run `cd src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_write_sites` and record these failures for the
SUMMARY:

- the derived test fails on its events (the owner still sends `notify.uninstalled` for the entry-less survivor);
- the size case fails on its entry (the owner leaves it unchanged);
- the guard fails on the key set.

Run `cargo fmt -p gamelib-steamlib`, then commit only `golden_write_sites.rs` as
`test(quick-261203-qap): a surviving copy is announced without an entry, and a non-numeric size re-points (RED)`.

**GREEN.** In `uninstall_absent`:

1. Make the survivor arm `(Some((surv_source, fields)), _)`, so it matches with or without an entry.
2. Delete the not-a-number early return at the top of that arm and its log line. `install_object` already coerces the size
   through `size_on_disk_bytes`, so a SizeOnDisk that is not a number is written as `0 B` (todo c).
3. Keep the copy-survives notice built from `title` (empty when no entry is held) and the two `copy_source_label` labels.
   Keep the single `edit_existing(app_id, PersistClass::Coalesced, vec![status done, notice], write_installed(...))` call:
   - with an entry, it re-points the install and pushes it, then sends the status and the notice, in the recorded order;
   - without one, it writes and fabricates nothing, and the status and the notice still go out (todo a).
4. Remove the `crate::groups` import that the deleted check used, if nothing else in the file uses it. The compiler's
   unused-import warning names it.
5. Rewrite the doc comment of `uninstall_observe_with` (:746-753). The sentence about a non-numeric survivor doing nothing
   becomes:
   - a survivor's size is read as `size_on_disk_bytes` reads it, so a value that is not a number is `0 B`, as the install
     poll's handler path records;
   - a surviving copy sends the copy-survives notice whether or not the owner holds an entry;
   - with no entry and no survivor only the status goes out;
   - all three are quick 261203-qap, fixing the quirks Phase 89 copied (D-20).

Add two keys to `deltas.json`, in the same style:

- `write_sites--poll-uninstall-size-not-numeric`. The reason says:
  - quick 261203-qap and the todo slug;
  - the TS threw `TypeError: Invalid number` at `getFileSize(Number(...))` before any effect, so the badge stayed on the
    removed copy's path and the poll retried until its cap;
  - the owner coerces as `size_on_disk_bytes` does, as the handler path recorded in
    `poll_events--edge-03-installed-non-numeric-size-64-char-buildid`;
  - the expectation is derived from `write_sites--poll-uninstall-native-survivor`, which differs only in SizeOnDisk, with
    `install_size` replaced by that recorded `0 B`, and the bytes come from `library_text_after`;
  - never re-recorded.
- `uninstall-survivor-without-an-entry` (a rule, not a case). The reason says:
  - quick 261203-qap and the todo slug;
  - no recorded case has a surviving copy and no entry, and none can be recorded since the oracle was retired in 89-19;
  - the TS sent `done` and `notify.uninstalled`;
  - the owner sends `done` and the copy-survives notice with the labels it sends with an entry and an empty title, writes
    nothing, and fabricates no entry;
  - the replay derives one case from each of the three named survivor cases with the library emptied.

Run the `<verify>` commands. Start the whole-crate test run with `run_in_background` if it is slow. Then commit
`reconcile.rs` and `deltas.json` as
`fix(quick-261203-qap): a Steam uninstall that leaves a copy says so with or without an entry, and reads a non-numeric size as 0 B`.
  </action>
  <verify>
    <automated>set -o pipefail; cd src-tauri && cargo test -j 2 -p gamelib-steamlib --test golden_write_sites 2>&1 | grep -E "golden write_sites\(uninstall\): compared|test result"   # EXPECT exit 0, "compared 11" and "test result: ok. 5 passed; 0 failed"</automated>
    <automated>set -o pipefail; cd src-tauri && cargo test -j 2 -p gamelib-steamlib 2>&1 | grep -E "^test result|FAILED|panicked"   # EXPECT exit 0, every line "test result: ok", no FAILED; total passed = Step 0 total + 2</automated>
    <automated>out=$(cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamlib --all-targets --message-format=short 2>&1) && echo "steamlib warnings: $(printf '%s\n' "$out" | grep -cE 'gamelib-steamlib.*warning')"   # EXPECT exit 0 and a count not above the Step 0 count</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamlib --check   # EXPECT exit 0. Prettier has no Rust parser and deltas.json is prettier-ignored (both measured), so this task carries no prettier check</automated>
    <automated>test "$(grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-steamlib/src/reconcile.rs | grep -c 'is_nan')" = 0   # EXPECT exit 0: the not-a-number early return is gone from code</automated>
    <automated>node -e "const k=Object.keys(require('./src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json')).sort().join();if(k!=='uninstall-survivor-without-an-entry,write_sites--poll-uninstall-native-no-entry,write_sites--poll-uninstall-size-not-numeric')process.exit(1)"   # EXPECT exit 0</automated>
    <automated>out=$(git log --format= --name-only --grep='quick-261203-qap' -- src-tauri/crates/gamelib-steamlib/tests/fixtures/golden) && test "$(printf '%s\n' "$out" | sed '/^$/d' | sort -u)" = src-tauri/crates/gamelib-steamlib/tests/fixtures/golden/write_sites/deltas.json   # EXPECT exit 0 after the commits: no recorded case and no MANIFEST.json changed</automated>
  </verify>
  <done>A surviving copy is announced with the copy-survives notice whether or not an entry is held, with the labels it carries with an entry, and nothing is written or fabricated without one. A non-numeric survivor size re-points the entry with `install_size` `0 B`. Both are pinned by expectations derived from recordings. The crate's tests pass, clippy and fmt are clean, `deltas.json` is the only golden path touched, and the RED commit and the fix commit are made.</done>
</task>

<task type="auto">
  <name>Task 3: pollUninstallOnce describes what the owner now announces; close the three todos</name>
  <files>src/backend/storeManagers/steam/library/uninstallPolling.ts, .planning/todos/pending/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md, .planning/todos/completed/2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled.md, .planning/todos/pending/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md, .planning/todos/completed/2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title.md, .planning/todos/pending/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md, .planning/todos/completed/2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing.md</files>
  <read_first>
    - src/backend/storeManagers/steam/library/uninstallPolling.ts (the `pollUninstallOnce` doc comment, lines 34-42)
    - .planning/todos/completed/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md (the form of a `## Resolution (2026-12-03)` section)
  </read_first>
  <action>
**Step 0.** Run
`pnpm exec jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts`
and record each suite's result. Both read this file's source.

**Doc comment.** Edit only the `pollUninstallOnce` doc comment in `uninstallPolling.ts`; no code line changes. Replace the
clause that lists the confirmed "Game Uninstalled" or "copy survives" toast with what the owner does now (quick
261203-qap):

- a surviving copy on another root gets the copy-survives notice whether or not the library holds an entry, and a
  SizeOnDisk that is not a number reads as 0 B;
- a confirmed full uninstall gets the "Game Uninstalled" toast only when the owner holds an entry; otherwise only the
  `done` status goes out.

Keep the rest of the comment, keep the D-01, D-10 and D-02 references, and keep the existing wrap width. Run the prettier,
eslint and jest lines of `<verify>`. Commit `uninstallPolling.ts` alone as
`docs(quick-261203-qap): pollUninstallOnce says what the owner announces after an uninstall`.

**Close the todos.** `git mv` each of the three todos from `.planning/todos/pending/` to `.planning/todos/completed/`,
keeping the file name, frontmatter and body. Append a `## Resolution (2026-12-03)` section to each, in plain sentences,
saying only what was run: commit hashes, the RED failure lines, and test counts before and after.

- **(b), confirmed uninstall with no entry.** Fixed in the Task 1 fix commit. Where the todo was not exact: the golden case
  it asks to be recorded first already existed (`write_sites--poll-uninstall-native-no-entry`, 89-04). It stays as
  recorded and replays as a named delta.
- **(a), survivor without an entry.** Fixed in the Task 2 fix commit. Where the todo was not exact:
  - no case could be recorded first, because the `write_sites` oracle and the TS branches it recorded were deleted in
    89-19. The replay instead derives the case from the three recorded survivor cases with the library emptied, and
    `deltas.json` names the rule `uninstall-survivor-without-an-entry`;
  - the notice's title is empty, since there is no entry to name. Its body carries the removed and survivor labels, the
    same as with an entry.
- **(c), non-numeric size.** Fixed in the same commit. The case replays as a delta derived from
  `write_sites--poll-uninstall-native-survivor`.

In every Resolution, note that the TS file the todo names holds no branch any more, so its change is its doc comment (the
docs commit). Note also that `gamelib-steampoll`'s uninstall loop was left as it is: its notice title comes from the
poll's cached title.

Commit the six todo paths, as shown by `git status` after the `git mv`, as
`docs(quick-261203-qap): close the three Steam uninstall announcement todos`. Then run `graphify update .` and write the
SUMMARY.
  </action>
  <verify>
    <automated>npx prettier --check src/backend/storeManagers/steam/library/uninstallPolling.ts   # EXPECT "All matched files use Prettier code style!"; the path is "ignored": false, typescript (measured). The todo files are under .planning/ and prettier-ignored (measured), so they carry no prettier check</automated>
    <automated>pnpm exec eslint src/backend/storeManagers/steam/library/uninstallPolling.ts   # EXPECT exit 0</automated>
    <automated>pnpm exec jest --runTestsByPath src/backend/__tests__/steamLibPortComplete.test.ts src/backend/__tests__/steamLibShimSchedule.test.ts   # EXPECT no failure that Step 0 did not already show</automated>
    <automated>d=$(git log -1 -p --format= --grep='pollUninstallOnce says what the owner announces' -- src/backend/storeManagers/steam/library/uninstallPolling.ts) && test -n "$d" && test -z "$(printf '%s\n' "$d" | grep -E '^[+-][^+-]' | grep -vE '^[+-][[:space:]]*(/\*\*|\*)')"   # EXPECT exit 0: the docs commit exists and changed only doc-comment lines</automated>
    <automated>for t in 2026-11-29-steam-uninstall-survivor-without-an-entry-announces-uninstalled 2026-11-29-steam-confirmed-uninstall-with-no-library-entry-announces-uninstalled-with-an-empty-title 2026-11-29-steam-uninstall-observe-survivor-size-not-numeric-does-nothing; do test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" || { echo "not closed: $t"; exit 1; }; done   # EXPECT exit 0 and no output</automated>
    <automated>pnpm planning-gates   # EXPECT exit 0: the todo gate covers pending/ only, and nothing new was filed there</automated>
  </verify>
  <done>`pollUninstallOnce`'s doc comment matches what the owner does, with no code change. The three todos are in `completed/`, each with a Resolution naming what was run, the commits and the counts. Two docs commits are made, `graphify update .` has run, and the SUMMARY is written.</done>
</task>

</tasks>

<threat_model>
ASVS level 1, block on high. No threat here is high.

## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Steam's manifests on disk -> `ReconcileFs` -> `uninstall_absent` | the ACF `SizeOnDisk`, `installPath` and `buildid` of a surviving copy are file content GameLib does not control |
| owner -> renderer | the pushed entry, the `gameStatusUpdate` and the notification (title plus an i18n key with params) |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-qap-01 | Denial of service | a corrupt or hostile SizeOnDisk in a surviving copy's ACF | low | mitigate | Before this task the value made the observation return unchanged on every tick until the poll's cap, leaving a stale badge on a removed path. It now goes through `size_on_disk_bytes`, which returns a finite, non-negative number or 0, so the observation completes. The size-not-numeric delta replay pins it |
| T-qap-02 | Tampering | the entry-less arms of `uninstall_absent` | low | mitigate | The owner never fabricates an entry: `edit_existing` applies its edit only to a held entry. The derived survivor test asserts `None`, byte-identical files and 0 writes for each of the three survivor shapes, and the no-entry replay asserts the recorded null entry and bytes |
| T-qap-03 | Information disclosure | the copy-survives notice with no entry | low | accept | Its title is empty, and its params are two fixed source labels (`copy_source_label`), the same ones the recorded with-entry case sends. No path, size or other ACF content reaches the notification |
| T-qap-04 | Repudiation | no toast for a confirmed uninstall the library does not hold | low | accept | The `done` status still goes out, so no spinner is left hanging. The case only arises from a race with a Refresh that removed the entry, and the todo asks for exactly this |
| T-qap-SC | Tampering | package installs | low | accept | Nothing is installed: no manifest and no lockfile change |
</threat_model>

<verification>
- `cargo test -j 2 -p gamelib-steamlib` passes with two more tests than at Step 0. `golden write_sites(uninstall): compared 11` is printed.
- The pinned clippy shows no new warning in `gamelib-steamlib`, and `cargo fmt -p gamelib-steamlib --check` exits 0.
- `write_sites/deltas.json` holds exactly the three keys, and it is the only path under `tests/fixtures/golden` in this plan's commits.
- `uninstallPolling.ts` changed only in its doc comment, and its prettier, eslint and the two source-gate jest suites show no new failure.
- The three todos are in `completed/` with Resolutions, and `pnpm planning-gates` exits 0.
</verification>

<success_criteria>
- An uninstall that leaves another copy installed shows the copy-survives notice whether or not the library holds an entry, and never "Game Uninstalled".
- A confirmed uninstall of an app the library does not hold sends `done` and no untitled toast.
- A surviving copy with a non-numeric SizeOnDisk re-points the entry with `install_size` `0 B`, and the user gets the status and the notice.
- Every recorded `write_sites` case and `MANIFEST.json` is unchanged. Each difference is named in `deltas.json`, with an expectation derived from recordings.
- Six commits are made: two RED, two fix and two docs. Each is staged by explicit path, and none touches `boot_bounds.rs`, the SteamLogin test or the untracked planning files.
</success_criteria>

<output>
Create `.planning/quick/261203-qap-steam-uninstall-announcements-fix-the-three-uninstall-observ/261203-qap-SUMMARY.md` when done.
</output>
