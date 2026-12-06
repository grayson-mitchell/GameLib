---
phase: quick-261206-foe
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs
  - src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json
  - src-tauri/crates/gamelib-wine/tests/golden_wine_core.rs
  - src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-14-crossover/requests.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-14-crossover/events.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-crossover/requests.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-crossover/events.json
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
  - src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
  - src-tauri/crates/gamelib-launch/src/builders/env.rs
  - src-tauri/src/wine_dispatch.rs
  - src/backend/process/README.md
  - .planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md
files_deleted:
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-14-toolkit/ (git mv to download-mac-darwin-14-crossover/)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-toolkit/ (git mv to download-mac-darwin-22-crossover/)
  - .planning/todos/pending/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md (moved to completed/)
autonomous: true
requirements:
  - "quick:261206-foe"

estimate:
  tokens: 70000
  raw_tokens: 70000
  tasks: 3
  confidence: low

must_haves:
  truths:
    - "Locked decision (D-01): `is_mac_sonoma_or_higher` answers true on macOS exactly when the Darwin release's major is 23 or more (Sonoma is Darwin 23; the Game Porting Toolkit requires Sonoma). Darwin 14 to 22 (OS X 10.10 to Ventura) answer false; any other OS, an absent release and a non-numeric major answer false, as before"
    - "`download_default_wine` on a Darwin 22 (Ventura) or Darwin 14 Mac installs the `Wine-Crossover` release and logs `macOS is not Sonoma or higher`; on Darwin 23 it still installs `Game-Porting-Toolkit` (`download-mac-darwin-23-toolkit` replays unchanged)"
    - "`valid_wine`, and through it the `wine_valid` op the renderer's `wine.isValidVersion` runs, reports a present toolkit invalid on Darwin 14 to 22 and valid on Darwin 23 or later. The validity check and the default download share the one function, so they still agree"
    - "check_wine golden: the cases recorded as `download-mac-darwin-14-toolkit` and `download-mac-darwin-22-toolkit` are renamed `download-mac-darwin-14-crossover` and `download-mac-darwin-22-crossover` (id in `cases.json` and expected dir). Their `requests.json` and `events.json` are byte-identical to the recorded `download-mac-darwin-13-crossover` case's; their `input.json`, `result.json`, `dialogs.json`, `log.json` and `writes.json` are byte-identical to the recordings. `deltas.json` gains `sonoma-is-darwin-23`, whose reason opens `quick 261206-foe:`, and the replay requires it to be used by exactly those two cases. MANIFEST stays `count: 49`"
    - "builders golden: `deltas.json` gains four `replace` records (`sonoma-mac-bare-14` and `sonoma-mac-darwin-22`, each `result.json` -> false and `events.json` -> the not-Sonoma line pair); no recorded builders file changes"
    - "`valid_wine.json`: `toolkit-present-darwin-14` expects false; new vectors `toolkit-present-darwin-22` (false) and `toolkit-present-darwin-23` (true) bring the list to 21"
    - "No TypeScript code changes: the TS `isMacSonomaOrHigher`, `downloadDefaultWine` and `validWine` were deleted by the 87/88.1 ports. The one prose mention in the TS tree, the loose-ends line in `src/backend/process/README.md`, records the fix"
    - "The pending todo is moved to `completed/` by `git mv`, with `resolved: 2026-12-06` and a `## Resolution (quick 261206-foe, 2026-12-06)` section"
  artifacts:
    - path: src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs
      provides: "the threshold 23, its rewritten docs, the renamed toolkit test and a direct boundary test of `is_mac_sonoma_or_higher`"
      contains: "major >= 23"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
      provides: "two delta reasons: the existing one byte-identical and `sonoma-is-darwin-23`"
      contains: "quick 261206-foe:"
    - path: src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
      provides: "`SONOMA_DARWIN_23_DELTA`, its used-set entry, the two-delta assertion and a test that the delta names exactly the cases it changes"
      contains: "sonoma-is-darwin-23"
    - path: src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json
      provides: "21 records: the 17 existing ones unchanged and 4 sonoma replace records"
      contains: "sonoma-mac-darwin-22"
    - path: src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json
      provides: "21 vectors with the Darwin 22/23 boundary pinned"
      contains: "toolkit-present-darwin-23"
  key_links:
    - from: src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs
      to: src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs
      via: "`download_default_wine` calls `is_mac_sonoma_or_higher(platform, host.darwin_release)` to pick `Game-Porting-Toolkit` or `Wine-Crossover`"
      pattern: "is_mac_sonoma_or_higher\\(platform"
    - from: src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs
      to: src-tauri/crates/gamelib-launch/src/builders/env.rs
      via: "the builders' logging wrapper calls the crate function through the `wine_is_mac_sonoma_or_higher` alias"
      pattern: "wine_is_mac_sonoma_or_higher\\("
    - from: src-tauri/crates/gamelib-launch/tests/utils_pieces.rs
      to: src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json
      via: "the replay inserts `SONOMA_DARWIN_23_DELTA` into its used set for each mac case whose Darwin major is 14 to 22, and asserts documented == used"
      pattern: "SONOMA_DARWIN_23_DELTA"
---

<objective>
Fix the Darwin threshold of the macOS Sonoma check, per locked decision D-01 (orchestrator): the check becomes Darwin major >= 23. Today `is_mac_sonoma_or_higher` (the Rust port of the TS `isMacSonomaOrHigher`) treats Darwin 14 (OS X 10.10) as Sonoma, so a Ventura Mac (Darwin 22) gets the Game Porting Toolkit as its default wine where it should get Wine-Crossover, and the wine validity check accepts a toolkit on any macOS from 10.10.

Purpose: resolve the pending todo `2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md`. Its "needs a decision" is settled by D-01. Per the regretted parity-quirk rule (memory note), the port gets fixed now, in one step, with no new todo.

Planning-time finding: no TypeScript code is left to change. `isMacSonomaOrHigher` and `downloadDefaultWine` are forbidden identifiers in `src/backend/__tests__/launchPortComplete.test.ts` (deleted by the 88.x ports), and the TS `validWine` is gone too (`engineWinePortComplete.test.ts`: the renderer's `wine.isValidVersion` runs the Rust `wine_valid` op). The `utils.ts` and `wineCore.ts` line numbers the todo names are stale. The only TS-tree mention is prose in `src/backend/process/README.md`, which Task 2 updates.

Output: the threshold change in `gamelib-wine`, every golden and vector that pinned the old answer moved to the new one (with each slice's own delta convention), the docs that state the threshold corrected, and the todo completed.
</objective>

<execution_context>
@~/.claude/gsd-core/workflows/execute-plan.md
@~/.claude/gsd-core/templates/summary.md
</execution_context>

<context>
@.planning/todos/pending/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md
@src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs

Repo rules for this plan (CLAUDE.md, gamelib-conventions skill):
- Run cargo test output through a filter (`2>&1 | grep -E "^test result|FAILED|panicked" | tail -N`), never the full log. Re-run unfiltered only on one failing test.
- Formatter: every Rust path here has no prettier parser (`--file-info` reports `inferredParser: null`), so rustfmt covers it. Every JSON path written is under `src-tauri/crates/*/tests/fixtures` or `.planning`, and `.prettierignore` ignores both (`--file-info` reports `"ignored": true`, measured at planning). So `npx prettier --check` applies to one file only, `src/backend/process/README.md` (`"ignored": false`, markdown).
- Fixture JSON layout is `json.dumps(value, indent=2, ensure_ascii=False) + "\n"` for every file touched here (measured at planning). Write fixture JSON with a `python3 -I` script kept in the session scratchpad, never in the repo, and keep key order and record order.
- Commits: `gsd-tools commit` without `--files` sweeps all dirty `.planning` (memory note). The working tree has unrelated dirty files (see git status at session start). Stage only this plan's paths, and use `--files`.

Interfaces the executor needs (from the files, no exploration required):
- `gamelib_wine::wine_cmd::valid::is_mac_sonoma_or_higher(platform: Platform, darwin_release: Option<&str>) -> bool`: takes the text before the first `.`, trims it, parses it as u64, and compares it with a constant (line 51). `valid_wine(...)` calls it for `WineKind::Toolkit` on `Platform::Mac`.
- `gamelib_launch::builders::env::is_mac_sonoma_or_higher(ctx, release)`: logs `Checking if macOS is Sonoma or higher`, then `macOS is Sonoma or higher` or `macOS is not Sonoma or higher`, and delegates to the crate function above. The code does not change; its doc comment (line 81) does.
- `gamelib_launch::prepare::check_wine::download_default_wine`: on macOS it picks release type `Game-Porting-Toolkit` when the function answers true and `Wine-Crossover` when it answers false (lines 212-230).
- `tests/utils_pieces.rs` `replay_check_wine(case, used)` reads `expected/<id>/input.json` (`platform`, `osRelease`, `call`, `scripted`). `every_golden_check_wine_case_replays` asserts the documented key set of `check_wine/deltas.json` and the used set, both today exactly `{NO_WINE_FOUND_DELTA}`.
- `tests/golden_builders.rs` `Deltas` reads `builders/deltas.json` as an array of `{id, file, kind, rust, reason}`. Kind `replace` swaps the recorded file for `rust` before comparing. A reason must be over 20 chars, and every record must be used by a case. No code change is needed there.
</context>

<tasks>

<task type="tracer">
  <name>Task 1: Darwin threshold 23 end to end: the check, the default-wine download, the validity check, and every golden that pinned the old answer</name>
  <files>src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs, src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json, src-tauri/crates/gamelib-wine/tests/golden_wine_core.rs, src-tauri/crates/gamelib-launch/tests/utils_pieces.rs, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-14-crossover/requests.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-14-crossover/events.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-crossover/requests.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-crossover/events.json, src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json</files>
  <precondition>The TS `isMacSonomaOrHigher`, `downloadDefaultWine` and `validWine` are deleted: `grep -rn 'isMacSonomaOrHigher' src --include='*.ts' --include='*.tsx'` prints exactly one line, the forbidden-identifier entry in `src/backend/__tests__/launchPortComplete.test.ts`. Halt if any other line appears, because a TS copy would need the same change.</precondition>
  <action>
This task is over the 5-file guideline on purpose. Every file here is a pinned answer of the one function. If it were split, `golden_wine_core`, `golden_builders` or the `utils_pieces` check_wine replay would be red at a commit, and the todo asks for the change "in one deliberate step". Each edit is a few lines or a mechanical fixture write, so the context cost stays small. The one path being proven end to end: the Darwin release reaches `is_mac_sonoma_or_higher`, which decides `download_default_wine`'s release choice, which the check_wine golden replay checks.

1. Threshold (per D-01), in `src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs`:
   - Change the comparison constant in `is_mac_sonoma_or_higher` from 14 to 23. Change nothing else in its parsing: absent, empty or non-numeric still gives false, and a non-Mac platform still gives false.
   - Rewrite the fn doc comment: on macOS the Darwin release's major is at least 23, because Sonoma is Darwin 23 and the Game Porting Toolkit needs Sonoma. Keep its second sentence about other OSes and bad releases.
   - Rewrite the third D-19 bullet of the module doc. It should say the macOS check compares the Darwin kernel major to 23 (Sonoma). Then say the TS compared it to 14, so every macOS from OS X 10.10 passed, and that this was fixed in quick 261206-foe, recorded as the check_wine delta `sonoma-is-darwin-23`.
   - Rename the unit test `the_toolkit_needs_darwin_14_on_macos_only` to `the_toolkit_needs_darwin_23_on_macos_only`. Its table becomes: Mac "23.0.0" true, Mac "24.1.0" true, Mac "22.6.0" false, Mac "14.0.0" false, Mac "13.6.0" false, Mac "x" false, Mac None false, Linux "13.6.0" true, Linux None true.
   - Add a unit test `sonoma_is_darwin_23` that calls `is_mac_sonoma_or_higher` directly. Mac: "23.0.0", "23" and "26.1.0" give true; "22.6.0", "22", "14.0.0", "13.6.0", "", "abc" and None give false. Linux "24.1.0" and Windows "24.1.0" give false.
2. Validity vectors, in `src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json`:
   - Set `toolkit-present-darwin-14`'s `expected` to false.
   - Insert two vectors right after it, each a copy of it with only `id`, `release` and `expected` changed: `toolkit-present-darwin-22` (release "22.6.0", expected false) and `toolkit-present-darwin-23` (release "23.0.0", expected true). Use the same key order as the source vector. The file goes from 19 to 21 vectors. Every other vector stays byte-identical.
3. In `src-tauri/crates/gamelib-wine/tests/golden_wine_core.rs`:
   - Change the `VALID_FLOOR` doc line's count from 19 to 21. Leave the floor value alone.
   - In `the_documented_quirks_are_in_the_vectors_and_hold`, replace the 87-08 finding-1 comment and its two asserts. The new comment says the Darwin major is compared to 23 since quick 261206-foe (the TS compared it to 14). The asserts: `toolkit-present-darwin-23` passes; `toolkit-present-darwin-22`, `toolkit-present-darwin-14` and `toolkit-present-old-darwin-13` do not.
4. check_wine golden, following the shape of the existing `discovery-rejection-is-no-wine-found` entry (hand-edited outputs over recorded inputs, with an id-to-reason map):
   - `git mv` `expected/download-mac-darwin-14-toolkit` to `expected/download-mac-darwin-14-crossover`. Do the same for `-22-toolkit` to `-22-crossover`. The old names state the old answer.
   - In both renamed dirs, overwrite `requests.json` and `events.json` with byte copies of `expected/download-mac-darwin-13-crossover/requests.json` and `events.json`. At planning, the only differences were the install request's release object (Wine-Crossover 23.7.1 in place of Game-Porting-Toolkit 2.0) and event seq 3's text (`macOS is not Sonoma or higher`).
   - Leave `input.json`, `result.json`, `dialogs.json`, `log.json` and `writes.json` untouched.
   - In `cases.json`, change only the two entries' `id` values to the new names, at the same positions. `MANIFEST.json` is not edited (count stays 49).
   - The case `download-mac-darwin-23-toolkit` (osRelease 23.1.0) already pins Darwin 23 picking the toolkit, so no new case is added.
   - Add the key `sonoma-is-darwin-23` after the existing key in `check_wine/deltas.json`. Its reason opens `quick 261206-foe:` and states each of these in turn:
     - The TS `isMacSonomaOrHigher` compared the Darwin major of `os.release()` to 14 (OS X 10.10), so Darwin 14 to 22 (Yosemite to Ventura) answered "Sonoma or higher" and `downloadDefaultWine` installed Game-Porting-Toolkit.
     - Sonoma is Darwin 23 and the Game Porting Toolkit requires Sonoma, so the Rust compares to 23 and those Macs install Wine-Crossover.
     - The two cases recorded as `download-mac-darwin-14-toolkit` and `download-mac-darwin-22-toolkit` are renamed `download-mac-darwin-14-crossover` and `download-mac-darwin-22-crossover`.
     - Their `requests.json` and `events.json` were edited by hand to the recorded `download-mac-darwin-13-crossover` bytes, because the TS recorder is no longer in the tree.
     - Their other files and `MANIFEST.json` stay as recorded, and `download-mac-darwin-23-toolkit` still picks the toolkit.
     - The replay uses the delta for each mac case whose Darwin major is 14 to 22, and fails if it is documented and unused.

     The existing reason stays byte-identical.
5. In `src-tauri/crates/gamelib-launch/tests/utils_pieces.rs`:
   - Add `const SONOMA_DARWIN_23_DELTA: &str = "sonoma-is-darwin-23";` next to `NO_WINE_FOUND_DELTA`, with a doc line, and make the existing doc line plural ("the deltas ... documents").
   - Add a helper that returns an input's Darwin major: from `osRelease`, the text before the first `.`, parsed as u64, or None.
   - In `replay_check_wine`, right after `input` is read: if `input["platform"] == "mac"` and the major is in `14..=22`, insert `SONOMA_DARWIN_23_DELTA` into `used`.
   - In `every_golden_check_wine_case_replays`, the documented set and the used set must each equal `{NO_WINE_FOUND_DELTA, SONOMA_DARWIN_23_DELTA}`. Each reason must be over 40 chars, and the new one must start with `quick 261206-foe:`.
   - Add `#[test] fn the_check_wine_sonoma_delta_names_exactly_the_cases_it_changes`. It collects every case id whose `expected/<id>/input.json` is mac with a major in `14..=22`, and asserts that set is exactly `download-mac-darwin-14-crossover` and `download-mac-darwin-22-crossover`. It asserts the delta's reason names both ids. For each of the two, it asserts `requests.json` contains `"type": "Wine-Crossover"` and not `Game-Porting-Toolkit/2.0.tar.xz`, and `events.json` contains `macOS is not Sonoma or higher`. That way the delta cannot be satisfied by a fixture that still shows the old answer.
   - Update the module doc paragraph (lines 27-39) that says there is one documented difference: there are now two, and give the Sonoma one a sentence.
6. Builders golden, following that slice's convention (recordings stay byte-identical; `replace` records carry the Rust answer). Add four records to `builders/deltas.json` between the `launcher_wineLibFolders--...` record and `wrappers-pairwise-010`, in this order:
   - `sonoma-mac-bare-14` events.json
   - `sonoma-mac-bare-14` result.json
   - `sonoma-mac-darwin-22` events.json
   - `sonoma-mac-darwin-22` result.json

   Every record has `kind` "replace". Each events record's `rust` is the exact array in `expected/sonoma-mac-darwin-13/events.json`: the `Checking if macOS is Sonoma or higher` line, then the `macOS is not Sonoma or higher` line, both level info. Each result record's `rust` is false. Each reason opens `quick 261206-foe:` and says the TS compared the Darwin major to 14, so this release answered true. Sonoma is Darwin 23 and the toolkit needs it, so the Rust answers false and logs the not-Sonoma line. The 17 existing records stay byte-identical.
7. Run the verify block, then commit only this task's paths: the two git-mv renames and the 11 written files.
  </action>
  <verify>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-wine --lib wine_cmd::valid 2>&1 | grep -E "^test result|FAILED|panicked" | tail -5   # passed count, 0 failed [HEAD=3 EXPECT>=4 @0405ed071 GUARD MUTATION: put the constant back to 14 and sonoma_is_darwin_23 must fail on "22.6.0"]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-wine --test golden_wine_core 2>&1 | grep -E "^test result|FAILED|panicked" | tail -5   # passed count, 0 failed; includes the wine_valid op replay over all 21 vectors [HEAD=18 EXPECT==18 @0405ed071 GUARD MUTATION: set toolkit-present-darwin-22's expected back to true and every_valid_wine_vector_gives_the_recorded_boolean plus the wine_valid op replay must fail]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test utils_pieces check_wine 2>&1 | grep -E "^test result|FAILED|panicked" | tail -5   # passed count, 0 failed [HEAD=2 EXPECT==3 @0405ed071 GUARD MUTATION: copy the old Game-Porting-Toolkit request back into download-mac-darwin-22-crossover/requests.json and both the replay and the names-exactly test must fail]</automated>
    <automated>cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch --test golden_builders 2>&1 | grep -E "^test result|FAILED|panicked" | tail -5   # passed count, 0 failed [HEAD=5 EXPECT==5 @0405ed071 GUARD MUTATION: drop the sonoma-mac-darwin-22 result.json record and the replay must fail on that case]</automated>
    <automated>grep -c 'major >= 23' src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs; grep -c 'major >= 14' src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs   # new constant 1, old 0 [HEAD=0,1 EXPECT==1,==0 @0405ed071]</automated>
    <automated>E=src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected; for d in 14 22; do for f in requests events; do cmp -s $E/download-mac-darwin-13-crossover/$f.json $E/download-mac-darwin-$d-crossover/$f.json || echo "DIFF $d $f"; done; for f in input result dialogs log writes; do o=$(git show 0405ed071:$E/download-mac-darwin-$d-toolkit/$f.json) || { echo "GITFAIL $d $f"; continue; }; printf '%s\n' "$o" | cmp -s - $E/download-mac-darwin-$d-crossover/$f.json || echo "CHANGED $d $f"; done; test ! -e $E/download-mac-darwin-$d-toolkit || echo "OLD DIR $d"; done; echo done   # prints only "done" [HEAD=DIFF/CHANGED lines (renamed dirs absent) EXPECT=done @0405ed071]</automated>
    <automated>old=$(git show 0405ed071:src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json) && printf '%s\n' "$old" | python3 -I -c "import json,sys;old=json.load(sys.stdin);p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();new=json.loads(t);assert t==json.dumps(new,indent=2,ensure_ascii=False)+'\n','layout';ren={'download-mac-darwin-14-toolkit':'download-mac-darwin-14-crossover','download-mac-darwin-22-toolkit':'download-mac-darwin-22-crossover'};exp=[dict(c,id=ren.get(c['id'],c['id'])) for c in old];assert new==exp,'cases differ beyond the two ids';print(len(new))" src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json   # case count, only the two ids changed [HEAD=error:AssertionError EXPECT==49 @0405ed071]</automated>
    <automated>old=$(git show 0405ed071:src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json) && printf '%s\n' "$old" | python3 -I -c "import json,sys;old=json.load(sys.stdin);p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();d=json.loads(t);assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n','layout';assert list(d)==['discovery-rejection-is-no-wine-found','sonoma-is-darwin-23'],list(d);assert d['discovery-rejection-is-no-wine-found']==old['discovery-rejection-is-no-wine-found'];n=d['sonoma-is-darwin-23'];assert n.startswith('quick 261206-foe:') and 'download-mac-darwin-14-crossover' in n and 'download-mac-darwin-22-crossover' in n and '23' in n;print(len(d))" src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json   # key count [HEAD=error:AssertionError EXPECT==2 @0405ed071]</automated>
    <automated>old=$(git show 0405ed071:src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json) && printf '%s\n' "$old" | python3 -I -c "import json,sys;old=json.load(sys.stdin);p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();d=json.loads(t);assert t==json.dumps(d,indent=2,ensure_ascii=False)+'\n','layout';new=[x for x in d if x not in old];assert [x for x in d if x in old]==old,'existing records changed or reordered';assert [(x['id'],x['file']) for x in new]==[('sonoma-mac-bare-14','events.json'),('sonoma-mac-bare-14','result.json'),('sonoma-mac-darwin-22','events.json'),('sonoma-mac-darwin-22','result.json')],new;ev=[{'level':'info','text':'Checking if macOS is Sonoma or higher'},{'level':'info','text':'macOS is not Sonoma or higher'}];assert all(x['kind']=='replace' and x['reason'].startswith('quick 261206-foe:') and x['rust']==(ev if x['file']=='events.json' else False) for x in new);print(len(d))" src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json   # record count [HEAD=error:AssertionError EXPECT==21 @0405ed071]</automated>
    <automated>git diff --quiet 0405ed071 -- src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/expected src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/MANIFEST.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/MANIFEST.json; echo $?   # no recording or MANIFEST edited [HEAD=0 EXPECT==0 @0405ed071 GUARD MUTATION: write false into builders/expected/sonoma-mac-darwin-22/result.json and this prints 1; proves the builders change is deltas-only]</automated>
    <automated>old=$(git show 0405ed071:src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json) && printf '%s\n' "$old" | python3 -I -c "import json,sys;old=json.load(sys.stdin);p=sys.argv[1];t=open(p,encoding='utf-8',newline='').read();v=json.loads(t);assert t==json.dumps(v,indent=2,ensure_ascii=False)+'\n','layout';by={x['id']:x for x in v};assert by['toolkit-present-darwin-14']['expected'] is False and by['toolkit-present-darwin-22']['expected'] is False and by['toolkit-present-darwin-23']['expected'] is True;assert by['toolkit-present-darwin-22']['release']=='22.6.0' and by['toolkit-present-darwin-23']['release']=='23.0.0';assert all(x==by[x['id']] for x in old if x['id']!='toolkit-present-darwin-14');print(len(v))" src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json   # vector count [HEAD=error:KeyError EXPECT==21 @0405ed071]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml --check -p gamelib-wine -p gamelib-launch >/dev/null 2>&1; echo $?   # rustfmt over the two crates (the Rust files written here) [HEAD=0 EXPECT==0 @0405ed071 GUARD MUTATION: indent the new sonoma_is_darwin_23 fn by one extra space and this prints 1]</automated>
    <automated>for p in src-tauri/crates/gamelib-wine/tests/fixtures/vectors/valid_wine.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/cases.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/deltas.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/builders/deltas.json src-tauri/crates/gamelib-launch/tests/fixtures/golden/check_wine/expected/download-mac-darwin-22-crossover/requests.json; do npx prettier --file-info $p; done | grep -Ec '"ignored":[[:space:]]*true'   # every JSON path written is prettier-ignored [HEAD=5 EXPECT==5 @0405ed071 GUARD MUTATION: delete the src-tauri/crates/gamelib-launch/tests/fixtures line from .prettierignore and this prints 1; the gate exists to justify omitting --check, not to measure the change]</automated>
    Formatter: every JSON path this task writes is under an ignored fixtures tree (the file-info gate above proves it), and the Rust files have no prettier parser, so no `npx prettier --check` is written here; it would be a green that proves nothing. rustfmt covers the Rust.
  </verify>
  <done>On macOS, `is_mac_sonoma_or_higher` is true exactly for Darwin major 23 or more. The check_wine replay shows Darwin 14 and 22 installing Wine-Crossover and Darwin 23 installing the toolkit. The validity vectors pin the 22/23 boundary through the `wine_valid` op. The builders sonoma golden answers false for "22.6.0" and "14" through documented deltas. Every recorded input is byte-identical, and the task is committed with only its own paths.</done>
</task>

<task type="auto">
  <name>Task 2: Correct every doc that states the old threshold (check_wine, env builder, wine dispatch, sidecar README)</name>
  <files>src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs, src-tauri/crates/gamelib-launch/src/builders/env.rs, src-tauri/src/wine_dispatch.rs, src/backend/process/README.md</files>
  <action>
Doc and comment text only; no code changes in this task.

1. `src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs`, module doc, the paragraph at lines 29-33: replace its first sentence (the D-20 sentence that says Ventura gets the Game Porting Toolkit). The new sentence says that since quick 261206-foe, `isMacSonomaOrHigher` (`is_mac_sonoma_or_higher`) compares the Darwin major to 23, because Sonoma is Darwin 23 and the Game Porting Toolkit needs it. It then says the TS compared it to 14, so Darwin 14 to 22 got the toolkit, and the change is the delta `sonoma-is-darwin-23` in `golden/check_wine/deltas.json`. Keep the rest of the paragraph (the 261128-tot discovery sentences) verbatim.
2. Same file, the `download_default_wine` doc comment (line 193): the Darwin-major clause now reads "23 or more" (Sonoma) for `Game-Porting-Toolkit`, and `Wine-Crossover` below.
3. `src-tauri/crates/gamelib-launch/src/builders/env.rs`, the `is_mac_sonoma_or_higher` doc comment (line 81): on macOS the Darwin release's major is at least 23 (Sonoma). Keep the rest of the comment.
4. `src-tauri/src/wine_dispatch.rs`, the `darwin_release` doc comment (line 564): `validWine` compares it to 23 (Sonoma, Darwin 23) for a toolkit. Keep the rest.
5. `src/backend/process/README.md`, the "Known loose ends, status after 66.4" paragraph (lines 281-283): take the `isMacSonomaOrHigher()` clause out of the open items. Add it to the "Fixed since:" sentence: the Darwin threshold of `isMacSonomaOrHigher()` (now the Rust `is_mac_sonoma_or_higher`) is 23, Sonoma's kernel major (quick 261206-foe). Keep the quit-handler item and the `SteamUser.logout()` fix as they are. Keep the file's existing hard-wrap style (prettier's markdown `proseWrap` is the default, preserve).
6. Run the verify block, then commit only these four paths.
  </action>
  <verify>
    <automated>grep -c 'quirk kept as the TS has it' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs; grep -c 'sonoma-is-darwin-23' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs   # stale sentence gone, delta named [HEAD=1,0 EXPECT==0,>=1 @0405ed071]</automated>
    <automated>grep -c '14 or more' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs; grep -c '23 or more' src-tauri/crates/gamelib-launch/src/prepare/check_wine.rs   # download_default_wine doc [HEAD=1,0 EXPECT==0,==1 @0405ed071]</automated>
    <automated>grep -c 'is at least 14' src-tauri/crates/gamelib-launch/src/builders/env.rs src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs; grep -c 'is at least 23' src-tauri/crates/gamelib-launch/src/builders/env.rs src-tauri/crates/gamelib-wine/src/wine_cmd/valid.rs   # env.rs here, valid.rs from Task 1 [HEAD=1,1 then 0,0 EXPECT==0,0 then ==1,==1 @0405ed071]</automated>
    <automated>grep -c 'compares to 14' src-tauri/src/wine_dispatch.rs; grep -c 'compares to 23' src-tauri/src/wine_dispatch.rs   # darwin_release doc [HEAD=1,0 EXPECT==0,==1 @0405ed071]</automated>
    <automated>grep -c 'with the macOS major 14' src/backend/process/README.md; grep -c '261206-foe' src/backend/process/README.md   # loose end closed [HEAD=1,0 EXPECT==0,==1 @0405ed071]</automated>
    <automated>cargo fmt --manifest-path src-tauri/Cargo.toml --check -p gamelib-launch >/dev/null 2>&1; echo $?; rustfmt --check --edition 2021 src-tauri/src/wine_dispatch.rs >/dev/null 2>&1; echo $?   # both 0; rustfmt parses the files, so a broken doc comment fails here [HEAD=0,0 EXPECT==0,==0 @0405ed071 GUARD MUTATION: turn the env.rs doc line's leading triple slash into a bare word and the first prints 1]</automated>
    <automated>cargo check --manifest-path src-tauri/Cargo.toml -p gamelib-launch 2>&1 | grep -E "^(error|warning: unused)" | head -5; echo checked   # no errors printed [HEAD=checked EXPECT=checked @0405ed071 GUARD MUTATION: leave an unterminated block comment in check_wine.rs and an error line prints]</automated>
    <automated>npx prettier --file-info src/backend/process/README.md | grep -Ec '"ignored":[[:space:]]*false' && npx prettier --check src/backend/process/README.md 2>&1 | tail -1   # file-info 1, then the all-formatted line [HEAD=1 + "All matched files use Prettier code style!" EXPECT=same @0405ed071 GUARD MUTATION: add a trailing space after the edited README line and --check reports the file]</automated>
  </verify>
  <done>No doc in `gamelib-launch`, `gamelib-wine`, the shell's `wine_dispatch.rs` or the process README states a Darwin-14 Sonoma threshold. Each names 23 (Sonoma) and, where it records the TS difference, the `sonoma-is-darwin-23` delta. rustfmt, cargo check and prettier (README) are green, and the commit holds only these four paths.</done>
</task>

<task type="auto">
  <name>Task 3: Complete the todo with its resolution</name>
  <files>.planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md</files>
  <action>
1. `git mv .planning/todos/pending/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md .planning/todos/completed/`.
2. Then edit the moved file. Add `resolved: 2026-12-06` as the last frontmatter key, and append a `## Resolution (quick 261206-foe, 2026-12-06)` section of one short paragraph:
   - The decision: Darwin major 23 or more, because Sonoma is Darwin 23 and the Game Porting Toolkit requires it.
   - The TS functions were already deleted by the 87/88.1 ports, so the fix is the Rust `is_mac_sonoma_or_higher` in `gamelib-wine` (shared by `download_default_wine`, the builders' wrapper and `valid_wine`).
   - Darwin 14 to 22 now install Wine-Crossover and report a toolkit invalid.
   - Recorded as the check_wine delta `sonoma-is-darwin-23` (cases renamed to `download-mac-darwin-14-crossover` and `download-mac-darwin-22-crossover`), four builders `replace` deltas, and the `valid_wine.json` 22/23 vectors.
3. A recent quick task (261206-d5u) lost its Resolution edit because the edit came after the `git mv` and was not staged. So `git add` the completed path after editing. Then commit with `--files` naming both the completed path and the pending path (the deletion), and nothing else.
  </action>
  <verify>
    <automated>test -f .planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md && test ! -e .planning/todos/pending/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md; echo $?   # moved [HEAD=1 EXPECT==0 @0405ed071]</automated>
    <automated>grep -c '^## Resolution (quick 261206-foe, 2026-12-06)$\|^resolved: 2026-12-06$' .planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md   # heading and frontmatter key [HEAD=error:2 EXPECT==2 @0405ed071]</automated>
    <automated>grep -c 'sonoma-is-darwin-23\|download-mac-darwin-22-crossover\|valid_wine' .planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md   # the Resolution names the delta, the renamed case and the vectors [HEAD=error:2 EXPECT>=1 @0405ed071]</automated>
    <automated>pnpm -s planning-gates 2>&1 | tail -1   # gates passed; the todo gate covers pending/ only [HEAD=12/12 EXPECT=12/12 @0405ed071]</automated>
    <automated>s=$(git status --porcelain -- .planning/todos/completed/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md .planning/todos/pending/2026-11-25-is-mac-sonoma-or-higher-tests-the-darwin-major-against-14.md) && test -z "$s"; echo $?   # after the commit: nothing left unstaged or uncommitted for the todo; git's status is captured before the test [HEAD=0 (file tracked in pending) EXPECT==0 @0405ed071 GUARD MUTATION: edit the completed file after the commit and this prints 1]</automated>
    Formatter: the only path written is under `.planning/`, which is prettier-ignored, so no `npx prettier --check` is written here; it would be a green that proves nothing.
  </verify>
  <done>The todo is in `completed/` with `resolved: 2026-12-06` and a Resolution naming the threshold, the delta and the renamed cases. `pending/` no longer has it, planning-gates is 12/12, and the commit holds the move and the edit together.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries

| Boundary | Description |
|----------|-------------|
| OS -> shell | The Darwin release comes from `uname` (`wine_dispatch.rs` `darwin_release`) and is parsed as a number. The parsing is unchanged. |
| recording -> replay | Golden outputs are edited by hand where the TS recorder no longer exists, so a fixture could be bent to fit the code. |

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|-----------|----------|-----------|----------|-------------|-----------------|
| T-foe-01 | Tampering | check_wine and builders goldens | medium | mitigate | The renamed cases' `requests.json`/`events.json` must be byte-identical to the recorded `download-mac-darwin-13-crossover` case, and their other five files byte-identical to HEAD's recordings (Task 1 cmp gate). Builders recordings, cases and both MANIFESTs are unchanged (git-diff gate); the builders change is `replace` deltas only. Both delta files are layout- and content-checked, and the replay asserts the Sonoma delta is used by exactly the two cases it names (`the_check_wine_sonoma_delta_names_exactly_the_cases_it_changes`). |
| T-foe-02 | Denial of service | `valid_wine` on Darwin 14-22 | low | accept | Under D-01, a Mac on Ventura or older that has a Game Porting Toolkit selected now has it reported invalid. The launch then goes through the wine-change question or the Wine-Crossover download. This is the intended consequence of the locked decision (the toolkit requires Sonoma). The todo notes an older toolkit ran on Ventura; D-01 settles that in favour of 23. |
| T-foe-03 | Tampering | `is_mac_sonoma_or_higher` parsing | low | mitigate | Only the constant changes. The direct unit test `sonoma_is_darwin_23` pins the empty, non-numeric, bare-major and non-Mac answers, so a parsing regression fails. |
| T-foe-SC | Tampering | npm/pip/cargo installs | high | accept | No package is installed or added by this plan. |
</threat_model>

<verification>
After all three tasks, run the two crates in full with filtered output:
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-wine 2>&1 | grep -E "^test result" | grep -vc " 0 failed"` should print 0. [HEAD=0 of 14 result lines EXPECT==0 @0405ed071 GUARD MUTATION: any Task 1 golden left at the old answer makes this 1]
- `cargo test --manifest-path src-tauri/Cargo.toml -p gamelib-launch 2>&1 | grep -E "^test result" | grep -vc " 0 failed"` should print 0. [HEAD=0 of 28 result lines EXPECT==0 @0405ed071 GUARD MUTATION: any Task 1 golden left at the old answer makes this 1]

If either is non-zero, re-run only the failing test binary unfiltered.
- `git log --oneline -3` shows three commits for quick-261206-foe, and `git show --stat` of each lists only its task's paths. None of the unrelated dirty files from session start (for example `launchOverlay.ts`, `persist_window.rs`, `.planning/state.json`) may appear.
</verification>

<success_criteria>
- Ventura (Darwin 22) and every Darwin 14-22 Mac get Wine-Crossover as the default wine; Sonoma (Darwin 23) and later still get the Game Porting Toolkit.
- The validity check and the default-wine choice agree at the new threshold, through the one shared function.
- Every golden and vector that pinned the old answer is moved to the new one through that slice's own delta convention, with recordings byte-identical where the convention keeps them.
- No doc in the tree states the Darwin-14 threshold as current behaviour.
- The todo is completed; no new todo is filed (the fix lands in the port, per the regretted parity-quirk rule).
</success_criteria>

<output>
Create `.planning/quick/261206-foe-ismacsonomaorhigher-darwin-threshold-14-/261206-foe-SUMMARY.md` when done
</output>
