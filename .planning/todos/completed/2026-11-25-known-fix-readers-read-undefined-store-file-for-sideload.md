---
created: 2026-11-25T00:00:00.000Z
title: "The known-fix readers look up '<id>-undefined.json' for a sideload game; only readGamelibFixStatus guards it"
area: backend
severity: minor
platform: any
ready: code
files:
  - src/backend/knownFixes.ts
  - src-tauri/crates/gamelib-knownfix/tests/fixtures/golden/reader/expected/sideload-reads-the-undefined-store-file/result.json
---

## Problem

`readFixesFileWithin` builds the file name as `${appName}-${storeMap[runner]}${suffix}`, and
`storeMap.sideload` is `undefined`. For `runner: 'sideload'`, `readKnownFixes`,
`readKnownFixesWithLayer` and `readKnownFixProfile` therefore read `<appName>-undefined.json` (and
`.profile.json`) in every layer. `readGamelibFixStatus` is the one reader that guards it
(`if (storeMap[runner] === undefined) return null`), so for one title and one file the readers
disagree: a bundled `app1-undefined.json` gives a fix from `readKnownFixes` and `null` from
`readGamelibFixStatus`.

Quick 261024-tny fixed the same trap for steam ("never `<id>-undefined.json`") by adding the steam
store name, not by guarding the sideload one.

## Why it is minor

No file named `*-undefined.json` ships in `public/fixes`, and the remote feed has none. It is a latent
trap: a stray file with that name would be read and applied to a sideload title whose `appName`
matches, with the GameLib row saying there is no fix.

## Recorded, not fixed (D-20)

Phase 88 plan 05 records the behaviour as the golden `reader/expected/sideload-reads-the-undefined-store-file`
and the pairwise rows with `runner: sideload`. The Rust reader (88-08) replays it as recorded. Changing
it is a separate decision with its own golden diff: either every reader returns `null` for a runner with
no store name, or `readGamelibFixStatus` stops being the odd one out.

## Resolution (2026-11-29)

Fixed in quick 261129-cn3, in two commits: `b1c571a28` (Rust) and `67868188c` (the TS twin).

**The decision.** The first option: every reader returns None/null for a runner with no store word. The second option
(make `readGamelibFixStatus` read `-undefined.json` too) would have left the trap armed, so it was not taken. There is one
guard, at the single file opener, so no reader can diverge again.

**Where the code is now.** `src/backend/knownFixes.ts`, the file this todo names, was deleted in 88-16 (`df37a5534`). Its
readers are `gamelib-knownfix` `reader.rs`: `read_within` now starts with `store_suffix(runner)?` and builds the name from
the bound word, so all four readers (`read_known_fixes`, `read_known_fixes_with_layer`, `read_known_fix_profile`,
`read_gamelib_fix_status`) answer None for `sideload` before any name is built, any file is opened or any line is logged.
The private `file_store_word` helper (which turned the missing word into the text `undefined`) is gone, and so is the
separate early return in `read_gamelib_fix_status`. The synchronous twin `knownFixTwins.ts` (`readFixesFileWithin`, reached
for sideload titles through `withKnownFixEnv`) has the same guard. `remote.rs` and `utils/uninstaller.ts` already guarded
and are untouched.

**The golden diff.** The TS recorder was deleted, so nothing can re-record `golden/reader`, and no recorded JSON is edited.
The change is the named delta `sideload-has-no-fix-file` in `golden/reader/deltas.json`. `golden_reader.rs` and the twins'
vectors test each derive the want side on the test side (every `read` step whose runner is `sideload` answers null for
every reader and has no events), with no production call. `the_sideload_delta_changes_the_recorded_results` pins 10 sideload
read steps and exactly 9 changed cases of 125: `pairwise-015`, `-016`, `-017`, `-018`, `-027`, `-028`, `-035`, `-036` and
`sideload-reads-the-undefined-store-file` (the id is kept, it is a recorded golden name).
`knownFixesGamelibStatus--readgamelibfixstatus-sideload-null` was already all-null. In the TS comparisons the same 9 change
for `readKnownFixes` and 4 (`pairwise-016`, `-017`, `-028`, `-035`) for `readKnownFixProfile`. One downstream golden moves:
gamelib-launch `golden/builders` `known-fix-env-runner-sideload` gets a `replace` delta answering `{}` instead of
`{"RUNNER":"sideload"}`.

**Evidence.**

- RED (tests and deltas first): `every_reader_golden_replays` reported "9 of 125 cases differ"; the new unit test
  `a_runner_with_no_store_word_has_no_fix_file_and_every_reader_answers_none` failed; `every_builders_golden_replays`
  reported "1 differences over 124 cases: known-fix-env-runner-sideload: result.json". In the twin, the Windows-runnable
  guard case and its control failed (the twin returned the `-undefined.json` fix) while the count pins passed.
- Guard mutation: routing the name through `store_suffix(runner).unwrap_or("undefined")` again made the unit test fail and
  `golden_reader` report "9 of 125 cases differ". Restored, green.
- Unit coverage: with a malformed local `app1-undefined.json`, valid bundled and remote copies and a profile, all four
  readers answer None for sideload and the log stays empty (so the malformed file was never opened); a traversing
  `../escape` is None and silent; a bundled `app1-gog.json` is still read for `gog`.

**What ran on this Windows host.** `cargo test -p gamelib-knownfix` (lib 58, golden_reader 7), `-p gamelib-knownfix-cli -p
gamelib-launch -p gamelib-launch-cli` (golden_builders 5, with the `replace` delta used), `cargo test --bin gamelib-shell`
(1025 passed), `cargo fmt --check`, clippy 0 warnings; jest for the vectors test (the guard case, the delta documentation
check and both count pins run on win32) and the 104 related suites with no new failing suite against the pre-edit baseline
(the same 17 pre-existing red suites); `pnpm codecheck`, eslint and prettier on the three TS files.

**Owed to CI.** The twin-vs-golden replays inside `describeSkipOnWindows` in `knownFixTwins.vectors.test.ts` (ubuntu jest
only), and the POSIX legs of `golden_reader` (macOS and ubuntu in `rust-test.yml`).

No live-app run was made.
