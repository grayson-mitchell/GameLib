---
phase: quick-261128-tot
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/events.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/requests.json
  - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
  - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
  - .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md
files_deleted:
  - .planning/todos/pending/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md (moved to completed/)
autonomous: true
requirements:
  - "quick:261128-tot"

estimate:
  tokens: 50000
  raw_tokens: 50000
  tasks: 2
  confidence: low

must_haves:
  truths:
    - "When the game's wine and the default wine are both invalid and the alternative-wine discovery fails, `check_wine_before_launch` answers `Ok`, never `Err`. It logs one backend error line, `Error when looking for an alternative wine version Error: <category word>`, then goes on exactly as for an empty list: no dialog, then `download_default_wine`"
    - "For the recorded `check-alternatives-discovery-rejects` input (Linux, no release scripted), the answer is `{ ok: false, wineVersionAfter: <the game's own wine> }` with no dialog and no writes. After the rejected discovery come `wine_manager_refresh(true)`, `wine_manager_list` and the `Could not find default wine version` line, in the order `check-alternatives-empty-no-release` records them"
    - "When the default download succeeds after a failed discovery, the launch carries on with the downloaded wine: `ok: true`, with the game and global `wineVersion` writes equal to the recorded `check-alternatives-empty-download-success` result and writes"
    - "The change is one delta, `discovery-rejection-is-no-wine-found`, in `golden/check_wine/deltas.json`. The check_wine replay fails if it is documented but unused, or used but undocumented. The retired test-level fixed-reason delta is gone from `utils_pieces.rs`"
    - "`download_default_wine`'s own handling of a failed discovery (`download-linux-post-install-discovery-rejects`) does not change, and every other recorded check_wine case replays unchanged (49 compared, floor 49)"
    - "The new log line is fixed text followed by the discovery's category word (`discovery-failed` from `CtxPrepareDeps`). It never holds a path or an error message (prohibition 1)"
  artifacts:
    - path: src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
      provides: "check_wine_before_launch treats a failed discovery as an empty list"
      contains: "Error when looking for an alternative wine version Error: "
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
      provides: "the delta record, an object of one key"
      contains: "discovery-rejection-is-no-wine-found"
    - path: src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
      provides: "a check_wine replay that requires the delta, and the download-success unit test"
      contains: "NO_WINE_FOUND_DELTA"
  key_links:
    - from: src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
      via: "every_golden_check_wine_case_replays reads its keys and asserts documented == used == {NO_WINE_FOUND_DELTA}"
    - from: src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
      to: src-tauri/crates/gamelib-launch/src/prepare/deps.rs
      via: "PrepareDeps::discover_alternative_wine: Err(category word) becomes one log line and an empty list"
    - from: src-tauri/crates/gamelib-launch/src/lib.rs
      to: src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
      via: "the launch_check_wine_before_launch op maps Err(reason) to <op>:<reason>; after this a discovery failure no longer reaches it, only bad-args"
---

<objective>
A rejected alternative-wine discovery inside `checkWineBeforeLaunch` now counts as **no wine found**. It is logged as
fixed text and the check goes on into the default-wine download, the same path an empty discovery list takes. Today it
escapes the op as an `Err` (`launch_check_wine_before_launch:failed`). The Rust op and the `check_wine` golden change
together, and the change is recorded as one delta in `golden/check_wine/deltas.json`. The source todo is then closed
with a `## Resolution`.

Purpose: the two call sites of discovery now agree. `downloadDefaultWine` already catches, logs and goes on, and
`checkWineBeforeLaunch` now does too. A caller that does not wrap the check gets `ok: false` (the "was not possible to
launch" status) or a working downloaded wine, never a raw rejection.

Output: the op change in `check_wine.rs`. The golden case `check-alternatives-discovery-rejects` holds hand-edited
outputs. `deltas.json` holds the delta. The `utils_pieces.rs` replay requires the delta and has a new unit test for the
download-success path. The todo moves to `completed/`.
</objective>

<execution_context>
@$HOME/.claude/gsd-core/workflows/execute-plan.md
@$HOME/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/STATE.md
@CLAUDE.md
@.planning/todos/pending/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md

Load `Skill("gamelib-conventions")` before you write a `<verify>` block or touch a todo. This plan needs the formatter
rule and the todo rule.

**Where the code is now.** The todo's file refs (`src/backend/utils.ts:1209-1215`, `:1112-1128`) are stale. The wine
check was ported to Rust in 88.1-14. The TS `checkWineBeforeLaunch` in `src/backend/launchAdapters.ts:319` is now an
adapter over `checkWineBeforeLaunchRust` (`src/backend/launchrust/launchUtils.ts:45`). The logic lives in
`src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs`:
- `check_wine_before_launch` (from line 262) calls `deps.discover_alternative_wine()` at line 323 and turns any `Err`
  into its fixed reason with `?`. That is the defect.
- `download_default_wine` (from line 186) matches the same call at lines 236-256. On `Err(reason)` it logs
  `Error when changing wine version to default Error: {reason}` with `log_error` (not gated by `disable_logs`) and
  answers `None`. That is "the way the download path logs it".
- The module doc's D-20 paragraph (lines 26-28) and the fn doc (lines 263-264) both describe the escape.
- The op arm in `src/lib.rs:244-256` maps `Err(reason)` to `launch_check_wine_before_launch:<reason>`. It needs no
  change.
- The real deps (`src/prepare/deps.rs:548-578`) answer discovery failures with the category word `discovery-failed`.
  The scripted deps (`deps.rs:1043-1056`) answer each scripted reply in order. An `Err` is the case's `reject` text,
  and a call past the end is `Err("unscripted discovery call")`.

**The golden** (`src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/`, 49 cases, `MANIFEST.json`
count 49 and floor 49):
- Only two cases script a rejection: `check-alternatives-discovery-rejects` (a `check` call, the one that changes) and
  `download-linux-post-install-discovery-rejects` (a `download` call, unchanged).
- The `check-alternatives-discovery-rejects` input scripts Linux, both wines invalid, one discovery reply
  `{ reject: "wine discovery failed" }`, `releases: null`, `install: null` and no dialog.
- `check-alternatives-empty-no-release` is the empty-list case to mirror. It records events seq 1 and seq 6, and
  requests seq 0, 2, 3, 4 (`wine_manager_refresh`) and 5 (`wine_manager_list`).
- `deltas.json` is the empty array `[]` today, and no test reads it. The fixed-reason difference is recorded only at
  test level, as `REJECTION_DELTA` in `tests/utils_pieces.rs:74-77`, asserted used at line 1007.
- The TS recorder of 88.1-04 is no longer in the tree (no `src/` or `meta/` file names `golden/check_wine`), so this
  case cannot be re-recorded. It is edited by hand and the delta says so.
- Every other slice in this crate keys `deltas.json` as an object of `name -> reason`, except builders/gamescope, which
  use an array of per-file objects. The same test file reads `golden/epic_status/deltas.json` as an object at
  `utils_pieces.rs:532-549`. Use that object shape here so one file has one reading.

**The replay** (`tests/utils_pieces.rs`):
- `replay_check_wine` (line 776) scripts the deps from each case's `input.json`.
- It compares the result, the writes, the per-game log, the dialogs and one merged timeline:
  `call:<channel>:<args>`, `dialog` and `log:<level>:<text>`, ordered by the golden's `seq`. Request replies are not
  compared.
- `a_context_with_no_dialog_source_answers_every_question_as_a_dismissal` (line 1017) shows how to build deps by hand
  for a unit test.

**Baselines, measured at HEAD `0c35b55bf`, 2026-11-28:**
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces`: 6 passed, 0 failed.
- The whole crate (`cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch`): 299 passed, 0 failed,
  summed over 26 targets.
- `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check` exits 0.
- `cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings` exits 0.
- `pnpm planning-gates` is 12/12.
- `npx prettier --file-info` reports `{ "ignored": false, "inferredParser": null }` for both `.rs` paths, and
  `npx prettier --check` on a `.rs` path exits 2 (no parser).
- It reports `{ "ignored": true, "inferredParser": null }` for every fixture JSON path and every `.planning/` path.
- So no `npx prettier --check` is written into this plan. It would error on `.rs` and prove nothing on the ignored
  paths. `cargo fmt --check` is the formatter for the `.rs` files, and the JSON is hand-matched to its neighbours
  (2-space indent, trailing newline).

**The working tree is shared.** Other sessions have dirty files (`.planning/STATE.md`, `.planning/state.json`, spikes
and an untracked `gamelib-humble` fixture dir). Commit only this plan's paths, with the pathspec form
`git commit -m "<msg>" -- <path> <path> ...`. It commits exactly the named paths whatever else is staged. Never use
`-A`, `.`, a bare `gsd-tools commit`, or a `.planning` sweep. End every commit message with the session's attribution
lines.

Out of scope: `.planning/todos/pending/2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md`
(the launcher-level catch). Do not touch it or `src/backend/launcher.ts`. No TS file changes in this plan.
</context>

<tasks>

<task type="tracer" tdd="true">
  <name>Task 1: A failed alternative-wine discovery is no wine found, end to end: golden case, delta, replay and op</name>
  <files>src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/events.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/requests.json, src-tauri/crates/gamelib-launch/tests/utils_pieces.rs, src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs</files>
  <read_first>
    - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs (the whole file, 359 lines: the module doc, download_default_wine, check_wine_before_launch)
    - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs (lines 1-30 for the module doc, 67-80 for the consts, 528-550 for the epic_status deltas.json check to mirror, 578-1060 for the check_wine half)
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/ (all seven files)
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-empty-no-release/events.json and requests.json (the empty-list shape to mirror)
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-empty-download-success/input.json, result.json and writes.json (the unit test's script and expectations)
    - src-tauri/crates/gamelib-launch/tests/fixtures/golden/epic_status/deltas.json (the object shape of a delta)
    - src-tauri/crates/gamelib-launch/src/prepare/deps.rs lines 548-578 and 1043-1056 (the real category word and the scripted discovery replies)
  </read_first>
  <behavior>
    - every_golden_check_wine_case_replays: `check-alternatives-discovery-rejects` answers `{ ok: false, wineVersionAfter: <game wine> }`. Its timeline is the recorded seq 0-3, then `log:error:Error when looking for an alternative wine version Error: wine discovery failed`, `call:wine_manager_refresh:[true]`, `call:wine_manager_list:[]` and `log:error:Could not find default wine version`. No dialog, no writes. The other 48 cases replay unchanged, and `used` equals the documented key set `{discovery-rejection-is-no-wine-found}`
    - a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on: the `check-alternatives-empty-download-success` script, with its first discovery reply replaced by `Err("discovery-failed")`, answers that case's recorded result and writes. No dialog is asked. The timeline holds `log:error:Error when looking for an alternative wine version Error: discovery-failed` exactly once, right after the first `call:wine_discover_alternatives:[true]`
    - download-linux-post-install-discovery-rejects keeps answering `{ value: null }` with its recorded `Error when changing wine version to default Error: wine discovery failed` line (no change to download_default_wine)
  </behavior>
  <action>
    **RED.** Edit the golden case, the delta and the replay. Then run the tests and see them fail for the stated reason before touching `check_wine.rs`.

    (1) Golden, in `tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/`. Write each file with 2-space indent and a trailing newline, like its neighbours.
    - `result.json` takes the shape of `check-alternatives-empty-no-release/result.json`: `ok` false, and `wineVersionAfter` the game's stored wine object exactly as it is now (`name`, `type`, `bin`, `wineserver`).
    - `events.json`: keep the seq 1 entry as it is. Append a seq 4 entry (`level` `error`, `prefix` `Backend`, `text` `Error when looking for an alternative wine version Error: wine discovery failed`). Then append a seq 7 entry (`error`, `Backend`, `Could not find default wine version`), shaped like `check-alternatives-empty-no-release`'s seq 6 entry.
    - `requests.json`: keep seq 0, 2 and 3 byte for byte. The seq 3 rejected discovery, with its `rejected` key, stays as recorded. Append seq 5 (`channel` `wine_manager_refresh`, `args` `[true]`, `reply` null) and seq 6 (`channel` `wine_manager_list`, `args` `[]`, `reply` null). The list reply is null because `input.json` scripts `releases: null`.
    - Do not touch `input.json`, `dialogs.json`, `log.json`, `writes.json`, `cases.json` or `MANIFEST.json`. The input stays exactly as the TS recorded it.

    (2) `tests/fixtures/golden/check_wine/deltas.json`: replace the empty array with an object of one key, `discovery-rejection-is-no-wine-found`, in the `golden/epic_status/deltas.json` shape. The value is a reason of several sentences, more than 40 characters, that says all of the following:
    - The TS `checkWineBeforeLaunch` awaited `getAlternativeWine` with no catch, so a rejected discovery rejected the whole check with the discovery's text. Its recording of `check-alternatives-discovery-rejects` held the result `{ error: <the text>, wineVersionAfter: <the stored wine> }`, the one seq 1 event and requests ending at the rejected seq 3 discovery.
    - `downloadDefaultWine` catches the same call, logs it and goes on, so the two call sites disagreed.
    - Since quick 261128-tot, Rust treats a failed discovery as no wine found. It logs one backend error line, `Error when looking for an alternative wine version Error: ` followed by the discovery's category word (never a path or an error text), and then goes on as for an empty list: the default-wine download. With no release scripted, the answer is `ok: false` with the game's own wine kept, as in `check-alternatives-empty-no-release`.
    - The case's `result.json`, `events.json` (seq 4 and 7 added) and `requests.json` (seq 5 and 6 added) were edited by hand, because the TS recorder is no longer in the tree. Its `input.json`, `dialogs.json`, `log.json` and `writes.json`, and `cases.json` and `MANIFEST.json`, stay as recorded.
    - The replay uses the delta for each check case whose first scripted discovery is a rejection, and fails if it is documented and unused.

    (3) `tests/utils_pieces.rs`:
    - Remove the `REJECTION_DELTA` constant with its doc comment, and every use of it. In its place add `NO_WINE_FOUND_DELTA` with the value `discovery-rejection-is-no-wine-found` and a one-line doc: the delta `golden/check_wine/deltas.json` documents.
    - In `replay_check_wine`'s check arm, the `Ok(reply)` branch inserts `NO_WINE_FOUND_DELTA` into `used` when `scripted["alternatives"][0]` has a `reject` key.
    - The `Err` branch answers `{"error": <the reason Rust gave>}` and uses no delta. Any `Err` then differs from every recorded result, which is the point. Drop its old "the TS let the rejection escape" comment.
    - At the end of `every_golden_check_wine_case_replays`, replace the final `used` assertion with the epic_status block's three checks, against `check_wine_dir().join("deltas.json")`: the documented key set is exactly `{NO_WINE_FOUND_DELTA}`, its reason is longer than 40 characters, and `used` equals `{NO_WINE_FOUND_DELTA}`.
    - Rewrite the module doc's check_wine sentence (lines 24-27, from "Replay-level differences" to the end of that parenthesis). It now says the one documented difference is `discovery-rejection-is-no-wine-found` in `deltas.json` (quick 261128-tot). A rejected discovery is no wine found, so the one case that scripts it, `check-alternatives-discovery-rejects`, holds hand-edited outputs over the input the TS recorded. A documented delta no case uses, or a used one not documented, fails the test. Keep the rest of the module doc as it is.

    (4) Add `#[test] fn a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on` in the check_wine half.
    - Build a Linux `CheckRig` with no scripted dialog answers.
    - Script `ScriptedPrepareDeps` from `expected/check-alternatives-empty-download-success/input.json` the way `replay_check_wine` does: `unlisted_wines_valid` false, the validity of every listed wine, the stored releases, `install` success, the default wine and the timeline observer. The one exception: `alternatives_replies` is `Err("discovery-failed")` followed by that input's second reply list, in place of its empty first list.
    - You may factor the scripting out of `replay_check_wine` into a helper both use, as long as what the replay scripts does not change.
    - Run `check_wine_before_launch` and assert all of the following:
      - `ok` is true.
      - `wine_version` and `global_wine_version` are both the `Proton-CachyOS-9.0` wine, and `persist_game_wine` is true.
      - `{"ok": .., "wineVersionAfter": ..}` built as the replay builds it equals that case's `result.json`.
      - The writes built as the replay builds them equal `golden_writes` of that case.
      - `rig.dialogs.asked()` is empty.
      - The timeline holds `log:error:Error when looking for an alternative wine version Error: discovery-failed` exactly once, at the index right after the first `call:wine_discover_alternatives:[true]` entry.

    Run `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces` and record the RED in the SUMMARY. Expect exactly two failures:
    - `every_golden_check_wine_case_replays`, with `1 case(s) differ` naming `check-alternatives-discovery-rejects`, result want `ok: false` got the error `failed`.
    - The new test, failing on the `Err`.

    The other five tests pass. If anything else fails, stop and report it. Commit as `test(quick-261128-tot): a rejected wine discovery is no wine found in checkWineBeforeLaunch (RED)` with `git commit -m <msg> -- <the four fixture paths> src-tauri/crates/gamelib-launch/tests/utils_pieces.rs`.

    **GREEN.** Edit only `src/prepare/check_wine.rs`.
    - In `check_wine_before_launch`, replace the discovery line that ends in `?` with a `match`. `Ok(found)` is the list. `Err(reason)` calls `log_error(ctx, ...)` with `format!("Error when looking for an alternative wine version Error: {reason}")` and gives an empty `Vec`. The line is not gated by `args.disable_logs`, the same as `download_default_wine`'s line. It goes to the backend log only, never the per-game `log`.
    - The code below the match stays as it is: no first wine means the download arm.
    - Remove the second fixed-reason constant (the upper-case one whose value is `failed`), whose only use was that `?`. Keep `BAD_ARGS`.
    - Rewrite the fn doc: `Err` is the fixed reason `bad-args` for a game wine that is not an object. A failed alternative-wine discovery is no wine found: logged, then the default-wine download (quick 261128-tot).
    - In the module doc's D-20 paragraph, keep the `isMacSonomaOrHigher` quirk sentence. Replace the discovery clause with a sentence saying a failed alternative-wine discovery is no wine found since quick 261128-tot. It is logged as fixed text with the discovery's category word, the way `downloadDefaultWine` logs its own, and the check goes on to the default-wine download as for an empty list. The TS let it escape as a rejection, and the change is the delta `discovery-rejection-is-no-wine-found` in `golden/check_wine/deltas.json`.
    - Do not change `download_default_wine`, `deps.rs`, `lib.rs`, any other fixture or any TS file.

    Run `cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch`, then the checks below. Then run `graphify update .` once (CLAUDE.md; `graphify-out/` is gitignored and never staged). Commit as `fix(quick-261128-tot): treat a rejected wine discovery as no wine found in checkWineBeforeLaunch; record the delta` with `git commit -m <msg> -- src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs`. If `cargo fmt` reformatted `utils_pieces.rs`, also add that path.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces   # passed count, 0 failed [HEAD=6 EXPECT>=7 @0c35b55bf]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces a_rejected_discovery_is_no_wine_found   # passed count, 0 failed; the test does not exist at HEAD [HEAD=0 EXPECT==1 @0c35b55bf GUARD MUTATION: put the ? back on the discovery call]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces every_golden_check_wine_case_replays -- --nocapture 2>&1 | grep -c 'golden check_wine: compared 49 floor 49'   # every recorded case still compared [HEAD=1 EXPECT==1 @0c35b55bf GUARD MUTATION: delete the check-alternatives-discovery-rejects entry from cases.json to make the case pass]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch   # passed count summed over all targets, 0 failed [HEAD=299 EXPECT>=300 @0c35b55bf]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs | grep -c 'FAILED'   # code lines only, comments stripped: the constant and its one use are gone [HEAD=2 EXPECT==0 @0c35b55bf GUARD MUTATION: keep the constant and map the Err to it]</automated>
    <automated>grep -v '^[[:space:]]*//' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs | grep -c 'Error when looking for an alternative wine version Error: '   # code lines: the one new log line [HEAD=0 EXPECT==1 @0c35b55bf]</automated>
    <automated>grep -c 'Error when looking for an alternative wine version Error: wine discovery failed' src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/events.json   # [HEAD=0 EXPECT==1 @0c35b55bf]</automated>
    <automated>grep -c '"ok": false' src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json   # the result is a check answer, not an escaped rejection [HEAD=0 EXPECT==1 @0c35b55bf]</automated>
    <automated>grep -c -E '"channel": "wine_manager_(refresh|list)"' src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/requests.json   # the download path's two calls after the rejected discovery; their order is proven by the replay's timeline [HEAD=0 EXPECT==2 @0c35b55bf]</automated>
    <automated>python3 -c "import json;d=json.load(open('src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json'));print(int(isinstance(d, dict) and sorted(d) == ['discovery-rejection-is-no-wine-found']))"   # 1 when deltas.json is an object of exactly the one key [HEAD=0 EXPECT==1 @0c35b55bf GUARD MUTATION: leave deltas.json as an empty array and keep the delta at test level]</automated>
    <automated>grep -c 'discovery-rejection-fixed-reason' src-tauri/crates/gamelib-launch/tests/utils_pieces.rs   # whole file, docs included: the retired test-level delta is gone [HEAD=2 EXPECT==0 @0c35b55bf]</automated>
    <automated>grep '^//!' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs | grep -c '261128-tot'   # module doc records the change [HEAD=0 EXPECT>=1 @0c35b55bf]</automated>
    <automated>grep '^//!' src-tauri/crates/gamelib-launch/tests/utils_pieces.rs | grep -c '261128-tot'   # module doc records the delta [HEAD=0 EXPECT>=1 @0c35b55bf]</automated>
    <automated>log=$(git log --format= --name-only 0c35b55bf..HEAD --grep='quick-261128-tot') && printf '%s\n' "$log" | grep 'tests/fixtures/' | sort -u | wc -l   # distinct fixture paths in this plan's commits: deltas.json plus the case's result, events and requests [HEAD=0 EXPECT==4 @0c35b55bf]</automated>
    <automated>log=$(git log --format= --name-only 0c35b55bf..HEAD --grep='quick-261128-tot') && printf '%s\n' "$log" | grep -c -E 'input\.json$|cases\.json$|MANIFEST\.json$|dialogs\.json$|writes\.json$|log\.json$|Cargo\.(toml|lock)$|^src/'   # recorded inputs, manifests, dependencies and TS in this plan's commits (git's status is checked before the count) [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: also edit the case's input.json]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml -p gamelib-launch -- --check   # exit status; rustfmt is the .rs formatter [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: put both statements of the new Err arm on one line]</automated>
    <automated>cargo +1.99.1 clippy --manifest-path src-tauri/Cargo.toml -p gamelib-launch --all-targets -- -D warnings   # exit status [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: bind the reply in the new test to a variable that is never read]</automated>
    <automated>for p in src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs src-tauri/crates/gamelib-launch/tests/utils_pieces.rs src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/result.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/events.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/check-alternatives-discovery-rejects/requests.json; do npx prettier --file-info "$p" | grep -Eq '"ignored":[[:space:]]*true|"inferredParser":[[:space:]]*null' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0 (.rs has no prettier parser, the fixtures are prettier-ignored), so npx prettier --check is omitted; cargo fmt above is the formatter check [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: add src/backend/launchAdapters.ts to the list]</automated>
  </verify>
  <done>A rejected discovery inside `check_wine_before_launch` is logged as one fixed-text line and treated as an empty list, so the default-wine download runs. The recorded case answers `ok: false` with the download path's calls and lines, and the new unit test shows the launch carrying on with the downloaded wine. `deltas.json` documents `discovery-rejection-is-no-wine-found` and the replay requires it used. The test-level fixed-reason delta is gone. All 49 cases are compared, the crate is green, and fmt and clippy match baseline. There are two commits, RED then GREEN, each staged by explicit path.</done>
</task>

<task type="auto">
  <name>Task 2: The source todo is closed with its Resolution</name>
  <files>.planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md</files>
  <read_first>
    - .planning/todos/completed/2026-11-27-runner-result-window-counts-chunks-not-bytes.md (the `## Resolution` shape to match, the last section of the file)
  </read_first>
  <action>
    Move the todo from `.planning/todos/pending/` to `.planning/todos/completed/` with `git mv`, keeping the filename. Leave its frontmatter, `## Problem` and `## Solution` as they are. Append `## Resolution (2026-11-28, quick 261128-tot)` in the shape of the 261128-spr resolution. It states:
    - "Fixed", and the decision taken. The todo offered two options, and a failed discovery now counts as an empty list, so the download path runs. It does not count as a failed check (`false`), because that would skip the default-wine download an empty list gets, in exactly the case (both wines invalid) where the download is the self-heal. This also makes `checkWineBeforeLaunch` agree with `downloadDefaultWine`.
    - The two commit hashes from Task 1 (RED, GREEN).
    - What changed in `check_wine.rs`: the `match` on the discovery result, and the log line `Error when looking for an alternative wine version Error: <category word>` (live: `discovery-failed`, no path, no error text, not gated by `disableLogs`). The op's `Err` is now only `bad-args`, so `launch_check_wine_before_launch:failed` no longer comes from a discovery.
    - How the golden records it. The delta is `discovery-rejection-is-no-wine-found` in `golden/check_wine/deltas.json`, which went from an empty array to an object, the shape `golden/epic_status/deltas.json` has in the same test file. Name which files of `check-alternatives-discovery-rejects` were edited by hand (result, events, requests) and which stay as recorded (input, dialogs, log, writes, `cases.json`, `MANIFEST.json`), and say why: the TS recorder is no longer in the tree. Say that the test-level fixed-reason delta was retired, and that `download-linux-post-install-discovery-rejects` did not change.
    - The new unit test, `a_rejected_discovery_is_no_wine_found_and_the_default_download_carries_the_launch_on`, and what it holds against (`check-alternatives-empty-download-success`'s recorded result and writes).
    - The todo's file refs are stale. `src/backend/utils.ts` no longer holds the check (88.1-14 ported it to `gamelib-launch`), `src/backend/launchAdapters.ts` `checkWineBeforeLaunch` is an adapter over `checkWineBeforeLaunchRust`, and no TS changed.
    - The relation to `.planning/todos/pending/2026-11-28-launch-wine-check-and-persist-failures-escape-the-launch-with-nothing-released.md`. It stays open: a discovery failure no longer reaches that path, but the check can still reject (`bad-args`, `not-ready`, a failed transport call), and the persist of the bottle wine is untouched.

    Keep the file free of home paths and user names, and hand-match the surrounding corpus (the `.planning` tree is prettier-ignored). Run `pnpm planning-gates`. Commit the rename and the Resolution together with `git commit -m "docs(quick-261128-tot): close the check-wine discovery-rejection todo with its Resolution" -- .planning/todos/pending/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md`. The pathspec form takes the deletion and the addition and nothing else another session staged. Then run `git show --stat HEAD` and confirm exactly those two paths, shown as a rename.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md && test ! -e .planning/todos/pending/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md   # exit status [HEAD=error:1 EXPECT==0 @0c35b55bf]</automated>
    <automated>grep -c '^## Resolution' .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md   # the file is absent at HEAD [HEAD=error:2 EXPECT>=1 @0c35b55bf]</automated>
    <automated>grep -c 'discovery-rejection-is-no-wine-found' .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md   # the Resolution names the delta [HEAD=error:2 EXPECT>=1 @0c35b55bf]</automated>
    <automated>pnpm planning-gates   # gates passed, of 12; includes the todo frontmatter gate over pending/ [HEAD=12 EXPECT==12 @0c35b55bf GUARD MUTATION: leave a copy of the todo in pending/ with its ready: line removed]</automated>
    <automated>log=$(git log --format= --name-only 0c35b55bf..HEAD --grep='quick-261128-tot') && printf '%s\n' "$log" | grep -c -E '^src/|^src-tauri/src/|^\.planning/STATE\.md$|^\.planning/state\.json$|launch-wine-check-and-persist'   # TS, shell, other sessions' state and the out-of-scope todo in this plan's executor commits (git's status is checked before the count) [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: stage .planning/STATE.md into the docs commit]</automated>
    <automated>for p in .planning/todos/completed/2026-11-25-check-wine-before-launch-lets-a-failed-wine-discovery-escape-as-a-raw-rejection.md; do npx prettier --file-info "$p" | grep -Eq '"ignored":[[:space:]]*true' || echo "PRETTIER-SEES $p"; done | wc -l   # paths prettier would check: 0, because .planning is prettier-ignored, so npx prettier --check would prove nothing and is omitted [HEAD=0 EXPECT==0 @0c35b55bf GUARD MUTATION: add src/backend/launchAdapters.ts to the list]</automated>
  </verify>
  <done>The todo is in `completed/` with a Resolution naming the decision, both commits, the log line, the delta and the hand-edited files, the unit test, the stale refs and the still-open launcher-level todo. Planning gates are 12/12. One docs commit holds exactly the rename.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| machine wine installs -> `discover_alternative_wine` -> `check_wine_before_launch` | the discovery reads the user's filesystem and the config. Its failure crosses into the op as a category word |
| `check_wine_before_launch` -> `gamelib.log` (`EngineCtx.log`) | the new line is written to the shared backend log. Prohibition 1: fixed text only |
| Rust reply -> TS adapter (`launchAdapters.ts`) | the reply's `wineVersion`/`globalWineVersion` become settings writes |
| hand-edited golden -> replay | the recorded TS evidence for one case is replaced by hand |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-261128-tot-01 | Information disclosure | the new `log_error` line in `check_wine_before_launch` | medium | mitigate | The line is the fixed text `Error when looking for an alternative wine version Error: ` plus the `Err` value. `CtxPrepareDeps` only ever answers the category word `discovery-failed` (`deps.rs:554`), never a path or an error message. The unit test asserts the exact live line |
| T-261128-tot-02 | Denial of service | a discovery failure now leads to the default-wine download (network, disk) where the check used to fail | low | accept | It is the same path, with the same bounds, that an empty discovery list already takes: the wine manager's install under the crate's registrant and shutdown token. No new wait is added |
| T-261128-tot-03 | Tampering | the game and global `wineVersion` writes after a failed discovery | low | mitigate | No new write kind. The writes are the downloaded wine only, as for an empty list, and the unit test holds them equal to the recorded `check-alternatives-empty-download-success` writes |
| T-261128-tot-04 | Repudiation | golden provenance of `check-alternatives-discovery-rejects` | low | mitigate | Only result, events and requests are edited. The input and the other recorded files are untouched (commit-scoped gate). The delta names each edited file and what the TS recorded, the replay fails on a documented-but-unused delta, and the original recording stays in git history |
| T-261128-tot-SC | Tampering | npm/pip/cargo installs | high | mitigate | No install in this plan: no dependency is added, and a commit-scoped gate proves no `Cargo.toml` or `Cargo.lock` is in this plan's commits. No package-legitimacy checkpoint is needed |
</threat_model>

<verification>
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch`: 0 failed, and at least one more passed than at
  HEAD (the new unit test). `utils_pieces` has 7 passed, and the check_wine replay prints
  `compared 49 floor 49`.
- `cargo fmt ... -p gamelib-launch -- --check` exits 0, and clippy on `gamelib-launch` matches its HEAD exit status.
- `pnpm planning-gates` is 12/12.
- The `--file-info` probes report 0 paths prettier would check, so no `npx prettier --check` is run. It errors on
  `.rs` and proves nothing on the ignored fixture and `.planning` paths.
- Three commits carry `quick-261128-tot` (RED, GREEN, docs), each committed with an explicit pathspec. Between them
  they touch exactly 4 fixture paths and no TS, input, manifest or dependency path.
</verification>

<success_criteria>
- A rejected alternative-wine discovery no longer escapes `checkWineBeforeLaunch`. It is one fixed-text backend log
  line, and the check goes on into the default-wine download exactly as for an empty list.
- The recorded case answers `ok: false` with the download path's calls and lines, and a download that succeeds carries
  the launch on with the downloaded wine.
- `download_default_wine` and every other recorded case are unchanged.
- The change is recorded as `discovery-rejection-is-no-wine-found` in `golden/check_wine/deltas.json`, and the
  replay requires it.
- The source todo is in `completed/` with a Resolution.
</success_criteria>

<output>
Create `.planning/quick/261128-tot-checkwinebeforelaunch-lets-a-rejected-wi/261128-tot-SUMMARY.md` when done. Record
the RED failures (both failing tests and their messages), the final per-target counts for `utils_pieces` and the crate
total, the clippy and fmt results, and the three commit hashes.
</output>
