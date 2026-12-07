---
phase: quick-261203-qas
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
  - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
  - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json
  - src/backend/storeManagers/steam/setupDownloads.ts
  - src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts
  - .planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
  - .planning/todos/completed/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
files_deleted:
  - .planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
autonomous: true
requirements: ["quick:261203-qas"]

estimate:
  tokens: 60000
  raw_tokens: 60000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "When the Steam client installer download fails after running frames, the Rust `steamSetupDownloadProgress` error frame carries the bytes and the percent of the last running frame: the replay of `client_setup--guided-download-fails` expects `running 1048576 25`, then `error 1048576 25`"
    - "When the CrossOver bottle's SteamSetup.exe download (TS `downloadSetupPayload`) fails after running frames, its error frame carries the bytes and the percent of the last running frame too"
    - "A download that fails before any progress still sends an error frame of 0 bytes and 0 percent, on both sides: `client_setup--guided-darwin-download-fails` replays exactly as recorded"
    - "The renderer's Downloads Setup row is removed on any error frame, whatever its percent; no renderer file changes, and `setupModel.test.ts` (which already folds an error frame of percent 100) passes unchanged"
    - "All 23 recorded `client_setup` cases and `MANIFEST.json` stay byte for byte as recorded. The one changed expectation is named in `client_setup/deltas.json` and derived from the recording by one rule, and a guard test proves the rule changes that case alone, at the error frame's percent alone"
    - "The todo `2026-12-02-steam-setup-download-error-frame-reports-percent-zero` is in `.planning/todos/completed/` with a `## Resolution (2026-12-03)` section, and no longer in `pending/`"
  artifacts:
    - path: "src-tauri/crates/gamelib-steamsvc/src/client_setup.rs"
      provides: "`ClientSetup::download_payload` remembers the last running percent beside the last bytes and sends it on the error frame"
      contains: "last_percent"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs"
      provides: "the rule that derives the error frame's expected percent from the recording, its delta table, and the widened guard test"
      contains: "261203-qas"
    - path: "src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json"
      provides: "the documented reason for the one changed expectation"
      contains: "client_setup--guided-download-fails"
    - path: "src/backend/storeManagers/steam/setupDownloads.ts"
      provides: "`downloadSetupPayload` sends the last running percent on its error frame"
      contains: "lastPercent"
    - path: "src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts"
      provides: "the error-frame test (after progress, and before any)"
      contains: "percent: 25"
  key_links:
    - from: "ClientSetup::download_payload on_progress (client_setup.rs)"
      to: "the error arm's self.progress(\"error\", ...)"
      via: "an AtomicU64 holding the percent of the last running frame, beside last_bytes"
      pattern: "last_percent"
    - from: "replayed_case (golden_client_setup.rs)"
      to: "client_setup_answers_and_launches_what_the_typescript_did"
      via: "the twin substitution, then the error-frame rule, applied to every case"
      pattern: "error_frame_keeps_last_percent"
    - from: "downloadSetupPayload progressCallback (setupDownloads.ts)"
      to: "the catch block's error frame"
      via: "lastPercent, set beside lastBytes"
      pattern: "percent: lastPercent"
---

<objective>
Close the `minor` todo `2026-12-02-steam-setup-download-error-frame-reports-percent-zero`: when the Steam setup payload download
fails, the `steamSetupDownloadProgress` error frame is `{state: 'error', bytes: <last>, percent: 0}`, although the running frames
before it carried a real percent. Make the error frame keep the percent of the last running frame, the same state its bytes already
come from, in both implementations:

- Rust `ClientSetup::download_payload` (`src-tauri/crates/gamelib-steamsvc/src/client_setup.rs`), the native Steam client installer
  (`kind: 'steam-client'`).
- TS `downloadSetupPayload` (`src/backend/storeManagers/steam/setupDownloads.ts`), still live for the CrossOver bottle's
  SteamSetup.exe (`kind: 'steam-bottle'`, called from `provisionBottle.ts`).

**The renderer was checked first, as the todo asks, and needs no change** (read on 2026-12-03 at `bf5727991`). The push has one
subscriber, `src/frontend/state/SteamSetupDownloads.ts`, which folds every frame through `applySetupDownloadEvent`
(`src/frontend/screens/DownloadManager/components/SetupDownloadItem/setupModel.ts`). That function keeps a frame only when
`state === 'running'` and deletes the kind's entry on `done` or `error`; `setupRowsInOrder` returns running rows only; and
`SetupDownloadItem/index.tsx` draws `row.percent` only for those rows. So no row ever drew an error frame's percent, and nothing
relies on 0 to mean "no progress to show". The todo's "jumps from 25 percent back to 0" never reached the screen: the row disappears.
This change makes the wire contract consistent; it has no visible effect. `setupModel.test.ts` already folds an error frame of
percent 100 and expects the row gone (its `it.each(['done', 'error'])`), so it pins the renderer half as it stands. The IPC schema
(`src/common/types/ipc/steam.ts`, `steamSetupDownloadProgress: z.tuple([z.custom(isObject)])`) puts no constraint on `percent`.

**Decisions (Claude's discretion; record them in the SUMMARY).**

- D-01, the definition both sides use: the error frame's `percent` is the percent of the last `running` frame sent by the same call
  (0 when only the opening `running 0 0` frame was sent). A tick without a usable total sends percent 0, so a later failure sends 0
  too: the error frame repeats what was last on the wire, it does not reach back for an older figure. The `done` frame stays 100.
- D-02, the golden: no recorded case file is edited, per the house rule of this family's harness (module doc of
  `golden_client_setup.rs`: "No recorded case file is edited") and of quicks 261203-7fy, -chw, -chx and -nwy. The changed
  expectation of `client_setup--guided-download-fails` becomes a documented delta in `client_setup/deltas.json`, derived from the
  recording by one rule, never by hand: within a step, the `percent` of an `error` `steamSetupDownloadProgress` frame is replaced by
  the `percent` of the last `running` frame before it in that step. The rule is applied to every case, and the guard test proves it
  changes exactly the documented case. `client_setup--guided-darwin-download-fails` is not a delta: its only running frame carried
  0, so the rule leaves it as recorded.
- D-03, the TS side gets no golden: its oracle is retired (`steamSvcClientSetup.oracle.test.ts` checks only the case list and the
  manifest) and `downloadSetupPayload` is covered by `setupDownloads.test.ts`, which gains the error-frame expectations.

Purpose: a failed setup download reports the progress it actually made, so the frame stream reads as one consistent story to any
consumer, present or future.
Output: the Rust and TS fixes, one rule-derived delta with its guard, two jest expectations, and the todo closed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
@src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
@src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
@src/backend/storeManagers/steam/setupDownloads.ts

Conventions: load `Skill("gamelib-conventions")` before writing a `<verify>`-relevant file. Prettier was measured for every path of
this plan on 2026-12-03 (prettier 3.7.4): `setupDownloads.ts` and `__tests__/setupDownloads.test.ts` are `"ignored": false`
(typescript). `client_setup.rs` and `golden_client_setup.rs` are `"ignored": false` with `"inferredParser": null` (no Rust parser),
so `cargo fmt` is their formatter. `client_setup/deltas.json` and everything under `.planning/` are `"ignored": true`, so a prettier
check over them would prove nothing and is left out on purpose; hand-match the surrounding file instead (`deltas.json` is a
2-space-indented object of one-line string values).

Baselines measured by the planner on 2026-12-03 (Windows): `cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup` is
3 passed, 0 failed ("golden client_setup: compared 23 floor 23"). The three jest suites this plan runs
(`setupDownloads.test.ts`, `setupModel.test.ts`, `steamSvcClientSetup.oracle.test.ts`) are 3 suites, 16 tests, all passed. Re-record
them at step 0 in case an earlier batch item moved anything.

Working tree: other files may already be modified (at planning time `src-tauri/crates/gamelib-steamlib/tests/boot_bounds.rs`,
`src-tauri/crates/gamelib-steamlib/tests/golden_write_sites.rs`,
`src/frontend/screens/Login/components/SteamLogin/__tests__/steamLoginPollLifecycle.test.tsx`, plus untracked `.planning/` files).
They are not this item's. Stage every commit by explicit path (`git add <path> ...`), never `git add -A` or `git add .`, and check
`git diff --cached --name-only` before each commit. Commit messages use the scope `quick-261203-qas` and end with the
Co-Authored-By trailer from your session's attribution reminder.

Windows: jest suites can be red locally at baseline (CI is ubuntu-only). If a suite is red at step 0, say so in the SUMMARY and judge
it by "no new failure", not by green.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: The Rust client-setup error frame keeps the last running percent, proven by the golden replay</name>
  <files>src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs, src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json, src-tauri/crates/gamelib-steamsvc/src/client_setup.rs</files>
  <read_first>
    - `src-tauri/crates/gamelib-steamsvc/src/client_setup.rs` lines 283-315: `progress` and `download_payload` (the `AtomicU64` `last_bytes`, the `on_progress` closure, the `done` and `error` arms); lines 423-437: `percent_of`.
    - `src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs` whole file (477 lines): the module doc (lines 1-25), `script_for` (`client_setup--guided-download-fails` scripts one tick `(1_048_576, Some(4_194_304))` then fails `boom`; `client_setup--guided-darwin-download-fails` scripts no tick then fails), `DELTA_TWINS`, `replayed_case`, `replay` (the per-step emits comparison near line 325), and the guard test `the_documented_deltas_are_exactly_those_this_replay_treats_differently` (lines 414-477).
    - `src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json` (two entries, both quick 261203-7fy) and the two recordings `client_setup--guided-download-fails.json` and `client_setup--guided-darwin-download-fails.json` in the same folder (read only; never edited).
    - For the house shape of a rule-derived delta: the module doc of `src-tauri/crates/gamelib-steamsvc/tests/golden_signout.rs` (lines 11-16) and `signed_out_case` in that file, and `check_documented_deltas` in `tests/signin_harness/mod.rs` (lines 615-676). Mirror their checks; do not import `signin_harness` into this test (it is not in scope here and would pull the sign-in harness into an unrelated binary).
  </read_first>
  <behavior>
    - Golden replay, `client_setup_answers_and_launches_what_the_typescript_did`: every one of the 23 cases replays against `replayed_case`, which now applies the error-frame rule after the twin substitution. `client_setup--guided-download-fails` expects the emits `running 0 0`, `running 1048576 25`, `error 1048576 25`; every other case expects exactly its recording (or its twin's, for the two 261203-7fy deltas).
    - Guard test (widened in place): `deltas.json` names exactly the union of the twin deltas and the error-percent deltas; the twin deltas are exactly the cases that seed a file under `steam_store/redist/` (the existing invariant, now scoped to the twins); each reason is over 150 characters, names its own quick (`261203-7fy` for a twin, `261203-qas` for the error-percent delta) and names no `/Users/` path; the error-frame rule, applied to every case of the family, changes exactly the cases of the error-percent table; and for `client_setup--guided-download-fails` the derived case differs from the recording in step 0 only, in that step's `emits` only, at the error frame's `args[0].percent` only (recorded 0, derived 25), with seed, op, input, result and outcomes the recorded ones.
  </behavior>
  <action>
**Step 0 (before any edit):** from `src-tauri`, run `cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup` and
`cargo test -j 2 -p gamelib-steamsvc --lib client_setup::`, and record the passed and failed counts for the SUMMARY.

**RED: the replay learns the new expectation first (D-02).** In `golden_client_setup.rs`:

1. Add a function `error_frame_keeps_last_percent(case: &Case) -> Case` that clones `case.value` and, for each step, walks the
   step's `emits` array in order: for an emit whose `channel` is `steamSetupDownloadProgress`, remember `args[0].percent` when
   `args[0].state` is `running`; when `args[0].state` is `error` and a running percent was remembered in this step, set
   `args[0].percent` to it. The remembered percent starts empty at each step. Nothing else moves (the bytes already come from the
   last frame and match). Return a `Case` with the same id and the edited value, built the way `replayed_case` builds its derived
   case (clone the case, replace `value`). Give it a doc comment in the house voice: quick 261203-qas, what the recorded TypeScript
   sent (percent 0 on the error frame after running frames with a real percent), and that the expectation is derived from the
   recording by this one rule, never by hand.
2. Add a table `ERROR_PERCENT_DELTAS: &[&str]` holding `client_setup--guided-download-fails`, with a doc comment saying these are
   the cases the rule changes, and that `client_setup--guided-darwin-download-fails` is absent because its only running frame
   carried 0.
3. Change `replayed_case` so it applies the twin substitution as today and then passes the result through
   `error_frame_keeps_last_percent`, for every case. Update its doc comment to say both.
4. Update the module doc (lines 17-21) to describe the second kind of delta beside the first, keeping the sentence that no recorded
   case file is edited.
5. Widen the guard test `the_documented_deltas_are_exactly_those_this_replay_treats_differently` exactly as the `<behavior>` block
   says. Concretely: `treated` becomes the union of the `DELTA_TWINS` ids and `ERROR_PERCENT_DELTAS`; the `seeds_a_payload`
   equality compares against the twin ids only; the per-reason check reads the expected quick from which table the key is in
   (`261203-7fy` for twins, `261203-qas` for error-percent) instead of the fixed `261203-7fy`; the existing twin loop iterates the
   twin ids only; and a new block applies `error_frame_keeps_last_percent` to every case of `load_family("client_setup")`, asserts the
   set of cases whose value changed equals `ERROR_PERCENT_DELTAS`, and for each such case asserts the step-0-emits-percent-only
   difference described in `<behavior>` (compare seed files, and per step op, input, result and outcomes for equality; then compare
   the emits frame by frame and require exactly one differing frame, an `error` frame, whose `args[0]` differs only at `percent`).
6. Add the key `client_setup--guided-download-fails` to `client_setup/deltas.json`, keeping the existing two entries and their
   order, with a one-line reason in the voice of the existing entries. It must name `Quick 261203-qas` and say: the recorded
   TypeScript sent the error frame with percent 0 after running frames that carried a real percent (this case records
   `running 1048576 25`, then `error 1048576 0`), a D-18 copy-as-recorded of 90-09; the Rust now keeps the percent of the last
   running frame on the error frame, the state its bytes already came from; the replay derives the expectation from the recording
   by one rule, never by hand (within a step, an error frame's percent becomes the percent of the last running frame before it),
   so only step 0's error frame moves, from 0 to 25, and the reply, the bytes and the downloadFile outcome are the recorded ones;
   `client_setup--guided-darwin-download-fails` is not a delta because its only running frame carried 0; the renderer removes a
   setup row on any error frame (`applySetupDownloadEvent`), so no row ever drew this percent; and `clientSetup.ts` went in 90-17, so
   this case is never re-recorded and this delta is its record. Over 150 characters, and no real home path in it.

Run `cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup`. The guard test must pass and
`client_setup_answers_and_launches_what_the_typescript_did` must FAIL, on `client_setup--guided-download-fails step 0: the emits
were [...]` with the Rust's `error` frame at percent 0 against the expected 25, and on that case alone. Record the failing line for
the SUMMARY. If anything else fails, stop and fix the rule or the guard before touching the crate.

**GREEN (D-01).** In `client_setup.rs` `download_payload`, add an `AtomicU64` `last_percent` initialised to 0 beside `last_bytes`.
In `on_progress`, compute `percent_of(received, total)` once, store it in `last_percent` beside the `last_bytes` store, and send it
on the running frame. In the `Err` arm, send the error frame with `last_bytes` and `last_percent`. The `Ok` arm keeps percent 100.
Update the doc comment of `download_payload` to say the error frame carries the bytes and the percent of the last running frame
(quick 261203-qas). Do not touch `percent_of`, `fetch_payload` or the module's other frames.

Re-run the replay: all 3 tests pass and every one of the 23 cases is compared. Then run the whole crate, `cargo fmt`, and pinned
clippy (the `<verify>` commands). Commit `client_setup.rs`, `golden_client_setup.rs` and `deltas.json` by explicit path as
`fix(quick-261203-qas): the Steam client setup error frame keeps the last running percent`.
  </action>
  <verify>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --test golden_client_setup   # EXPECT 3 passed, 0 failed (the same count as step 0, measured 3 by the planner) and the line "golden client_setup: compared 23 floor 23"</automated>
    <automated>cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast   # EXPECT 0 failed; the same passed count as a step-0 run of this command, because this task adds no test function (the guard test is widened in place)</automated>
    <automated>cd src-tauri && cargo fmt -p gamelib-steamsvc --check   # EXPECT exit 0. The formatter for the two Rust files: prettier has no Rust parser (measured). deltas.json is prettier-ignored (measured), so this task carries no prettier check</automated>
    <automated>cd src-tauri && cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets --message-format=short   # EXPECT no warning line that names gamelib-steamsvc (1.99.1 is the CI clippy pin, rust-test.yml, installed here)</automated>
    <automated>grep -c 'last_percent' src-tauri/crates/gamelib-steamsvc/src/client_setup.rs   # EXPECT 3 or more: the declaration, the store in on_progress, the load in the error arm</automated>
    <automated>node -e "const d=require('./src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json');const k=Object.keys(d);if(k.length!==3||!d['client_setup--guided-download-fails'].includes('261203-qas'))process.exit(1)"   # EXPECT exit 0: three documented deltas, the new one naming its quick</automated>
  </verify>
  <done>The Rust error frame of a failed installer download carries the last running percent; the golden replay compares all 23 cases with `client_setup--guided-download-fails` expecting `error 1048576 25` by a rule derived from its recording; the guard test pins that rule to that one case and that one field; no recorded case or `MANIFEST.json` is edited; the crate, fmt and pinned clippy are clean; one commit.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: The TS setup download (CrossOver bottle) error frame keeps the last running percent; the renderer is confirmed unaffected</name>
  <files>src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts, src/backend/storeManagers/steam/setupDownloads.ts</files>
  <read_first>
    - `src/backend/storeManagers/steam/setupDownloads.ts` (70 lines): `clampPercent`, `downloadSetupPayload`, `lastBytes`, the catch block.
    - `src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts` (4 tests): the `emitted()` helper, the `progressCallback?.(bytes, speed, percentage, ...)` call shape, and `emits error once and rethrows the same error`.
    - `src/frontend/screens/DownloadManager/components/SetupDownloadItem/setupModel.ts` and its `__tests__/setupModel.test.ts` lines 20-50 (the `it.each(['done', 'error'])` that folds a percent-100 frame): read only, to confirm the renderer reading in the objective before recording it in the SUMMARY.
  </read_first>
  <behavior>
    - New test, `the error frame keeps the bytes and percent of the last running frame`: `downloadFile` calls `progressCallback` with bytes 500 and percentage 25, then rejects with an `Error`; the call rejects with that same error, and `emitted()` equals `running 0 0`, `running 500 25`, `error 500 25`, all with `kind: 'steam-bottle'`.
    - The existing `emits error once and rethrows the same error` additionally asserts the full frames: `running 0 0` then `error 0 0` (a failure before any progress still reports 0, per D-01). Its existing `states` assertion stays.
    - The other three tests are unchanged and still pass.
  </behavior>
  <action>
**Step 0:** run the jest line of the `<verify>` block and record the suite and test counts (16 tests across the 3 suites at planning).

**RED:** add the new test and the extra assertion described in `<behavior>` to `setupDownloads.test.ts`, following the file's
existing style (a `mockImplementation` whose async body calls `progressCallback?.(...)` and then throws). Run the suite: the new test
must fail on the error frame's `percent` (0 received, 25 expected), and the extended existing test must pass. Record the failing
line for the SUMMARY.

**GREEN (D-01):** in `downloadSetupPayload`, add `let lastPercent = 0` beside `lastBytes`. In `progressCallback`, compute
`clampPercent(percentage)` once, store it in `lastPercent` beside the `lastBytes` assignment, and send it on the running frame. Send
`percent: lastPercent` on the catch block's error frame. The `done` frame keeps 100. Add one line to the function's doc comment: the
error frame carries the bytes and the percent of the last running frame (quick 261203-qas), matching `ClientSetup::download_payload`
in `gamelib-steamsvc`. The header comment's no-timer note stays true (no handle is added).

**Renderer (no edit):** confirm by reading that `applySetupDownloadEvent` deletes the kind's entry on any non-running frame and that
`setupRowsInOrder` returns running rows only, and run `setupModel.test.ts` with the others. Record in the SUMMARY that the renderer
does not rely on an error frame's percent (it never draws one), with the file and function names, so the todo's "the renderer's setup
row would need to be checked first" is answered. If, contrary to the planner's reading, any renderer code reads an error frame's
`percent`, stop and report it rather than editing the renderer under this task.

Run `pnpm -s codecheck`, the prettier check, then commit the two TS files by explicit path as
`fix(quick-261203-qas): the CrossOver setup download error frame keeps the last running percent`. Then run `graphify update .`
(its output is gitignored, so it leaves nothing to commit).
  </action>
  <verify>
    <automated>pnpm exec jest --runTestsByPath src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts src/frontend/screens/DownloadManager/components/SetupDownloadItem/__tests__/setupModel.test.ts src/backend/__tests__/oracle/steamSvcClientSetup.oracle.test.ts   # EXPECT 3 suites passed, 17 tests passed (16 at planning plus the new test), 0 failed</automated>
    <automated>pnpm -s codecheck   # EXPECT exit 0</automated>
    <automated>npx prettier --check src/backend/storeManagers/steam/setupDownloads.ts src/backend/storeManagers/steam/__tests__/setupDownloads.test.ts   # EXPECT "All matched files use Prettier code style!"; both are "ignored": false, typescript (measured 2026-12-03)</automated>
    <automated>grep -c 'percent: lastPercent' src/backend/storeManagers/steam/setupDownloads.ts   # EXPECT 1: the error frame</automated>
    <automated>test -z "$(git log --format= --name-only --grep='quick-261203-qas' -- src/frontend src/common src/preload)" && git diff --quiet -- src/frontend/screens/DownloadManager src/frontend/state/SteamSetupDownloads.ts   # EXPECT exit 0 after the commit: no renderer, shared-type or preload file was changed by this item</automated>
  </verify>
  <done>`downloadSetupPayload` sends the last running bytes and percent on its error frame (0 and 0 when no progress came); the jest suites are green with one more test; the renderer is confirmed, by reading and by its passing suite, never to draw an error frame's percent, and no renderer file changed; codecheck and prettier pass; one commit.</done>
</task>

<task type="auto">
  <name>Task 3: Close the todo</name>
  <files>.planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md, .planning/todos/completed/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md</files>
  <read_first>
    - `.planning/todos/completed/2026-12-02-steam-redeem-handler-repeats-the-schema-check.md`: the house shape of a closed todo (the original frontmatter and body kept as they were, then a `## Resolution (2026-12-03)` section: what was fixed and in which commits, where the todo was not exact, and the evidence with counts).
  </read_first>
  <action>
Move the todo with `git mv .planning/todos/pending/2026-12-02-steam-setup-download-error-frame-reports-percent-zero.md
.planning/todos/completed/`, keeping its frontmatter and body as they are, and append a `## Resolution (2026-12-03)` section in the
house shape. It says:

- Fixed in quick 261203-qas, naming the two `fix` commit hashes: Rust `ClientSetup::download_payload` and TS `downloadSetupPayload`
  both send the percent of the last running frame on the error frame (D-01), and a failure before any progress still sends 0.
- Where the todo was not exact: the renderer was checked first, as it asked. The Downloads Setup row never drew an error frame:
  `applySetupDownloadEvent` (`setupModel.ts`) deletes the row on any non-running frame, so the "jump from 25 back to 0" never reached
  the screen, and no renderer change was needed. The fix makes the wire contract consistent.
- The golden: `client_setup--guided-download-fails` and `MANIFEST.json` are kept as recorded; the case replays as a documented delta
  in `client_setup/deltas.json`, derived from its recording by one rule (D-02), and the guard test pins the rule to that one case
  and the error frame's percent alone. `client_setup--guided-darwin-download-fails` replays as recorded.
- Evidence: the RED lines recorded in Tasks 1 and 2, and the passed and failed counts of every `<verify>` command of Tasks 1 and 2
  (before and after), naming the OS they ran on.

The file is prettier-ignored (`.planning/`, measured), so hand-match the wrap and spacing of the completed todo named in
`<read_first>`. Commit the deletion and the new file by explicit path as
`docs(quick-261203-qas): close the setup-download error-frame todo`.
  </action>
  <verify>
    <automated>t=2026-12-02-steam-setup-download-error-frame-reports-percent-zero; test ! -e ".planning/todos/pending/$t.md" && grep -q '^## Resolution (2026-12-03)' ".planning/todos/completed/$t.md" && grep -q '^ready: code' ".planning/todos/completed/$t.md"   # EXPECT exit 0: moved, resolved, frontmatter kept</automated>
    <automated>out=$(git log --format= --name-only --grep='quick-261203-qas' -- src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden) && test "$(printf '%s\n' "$out" | sort -u)" = src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json   # EXPECT exit 0 after the commits: no recorded case and no MANIFEST.json changed, only deltas.json</automated>
    <automated>pnpm -s planning-gates   # EXPECT every planning gate passed (12/12 at the last recorded run); run with a 300000 ms timeout. No prettier check: every path this task writes is under .planning/, which is prettier-ignored (measured)</automated>
  </verify>
  <done>The todo is in `completed/` with its original frontmatter and a Resolution section carrying commits, the renderer finding and the evidence; `pending/` no longer holds it; only `deltas.json` changed under the goldens; planning gates pass; one commit.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| Rust shell / sidecar -> renderer | the one-way `steamSetupDownloadProgress` push; its payload is `{kind, state, bytes, percent}` only |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261203-qas-01 | Information disclosure | `steamSetupDownloadProgress` error frame (Rust `download_payload`, TS `downloadSetupPayload`) | low | mitigate | The error frame gains no field: only the value of the existing `percent` changes, computed from the same ticks. The URL and destination stay unsent; `setupDownloads.test.ts` `never emits the url or dest` keeps running unchanged in Task 2's jest line, and the Rust replay compares the full emitted frames of every case |
| T-261203-qas-02 | Tampering | golden recordings under `tests/fixtures/golden/client_setup/` | low | mitigate | No recorded case or `MANIFEST.json` is edited (D-02). The changed expectation is derived by a rule in code, the guard test fails if the rule touches any other case or any other field, and Task 3's `git log` check proves only `deltas.json` changed under the goldens |
| T-261203-qas-SC | Tampering | npm/pip/cargo installs | high | accept | This plan installs no package and changes no manifest or lockfile, so no legitimacy gate applies |
</threat_model>

<verification>
- `cd src-tauri && cargo test -j 2 -p gamelib-steamsvc --no-fail-fast` is 0 failed, with all 23 `client_setup` cases compared.
- The three jest suites are 17 passed, 0 failed.
- `cargo fmt --check`, pinned clippy, `pnpm -s codecheck`, the scoped prettier check and `pnpm -s planning-gates` all pass.
- `git log --grep='quick-261203-qas'` shows three commits; under the goldens only `client_setup/deltas.json` changed; no file under
  `src/frontend`, `src/common` or `src/preload` changed.
</verification>

<success_criteria>
- A failed setup download's error frame carries the bytes and percent of the last running frame in both the Rust and the TS
  implementations; a failure before any progress reports 0 and 0.
- The renderer question the todo raised is answered in writing (it never draws an error frame) and needed no change.
- The golden change is a documented, rule-derived delta with a guard, and no recording was edited.
- The todo is closed in `completed/` with a Resolution section.
</success_criteria>

<output>
Create `.planning/quick/261203-qas-steam-setup-download-the-error-progress-frame-keeps-the-last/261203-qas-SUMMARY.md` when done.
</output>
