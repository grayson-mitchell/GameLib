---
created: 2026-11-27T09:00:00.000Z
title: "callRunner finds a nile app name from the unfiltered argument list, so a trailing empty argument hides it"
area: launch
files:
  - src/backend/commandRunner.ts:148 (the nile finder returns commandParts.length - 1)
  - src/backend/commandRunner.ts:422 (appName is read before commandParts.filter(Boolean) at :429)
  - src-tauri/crates/gamelib-launch/tests/fixtures/golden/runner/expected/runner-appname-nile-trailing-empty/calls.json
severity: minor
platform: any
ready: code
---

## Problem

Recorded by the 88.2-01 `runner` golden (D-20: kept as recorded, not fixed there).
`callRunner` derives the app name from the command parts before it drops empty entries. For nile the name is
"the last part", so `['install', 'app-nile', '']` names the empty string, the call gets no app name, and its
abort id and track key become `Math.random().toString()`. `killTracked` for the game then cannot find the run.
The legendary and gog finders index from the command word, so an empty entry elsewhere does not move them
(`runner-appname-legendary-leading-empty` records that). No live call site passes an empty trailing part today.

## Solution

Not part of the port. The Rust runner replays the golden as it is. After that, decide whether the app name
should be read from the filtered parts, in one deliberate change recorded in `deltas.json`.

## Resolution (2026-12-04)

Closed by quick 261204-9n9 (commits 9022382b3 for the Rust rule, the re-recorded golden and the delta, 4395bfc2e
for the TS adapter pin).

- The rule. `call_runner.rs` `app_name_from_command_parts` now reads the app name from the non-empty parts, the argv
  the runner spawns, for every runner. The change sits in the function, not at the call site: moving the call below
  the empty-part filter would put it near the Windows reassignment of `parts` to the PowerShell form, so the call
  stays where it was with a one-line comment. `app_name_index` is unchanged.
- The finders. Legendary and gog index from the command word, so an empty part before the word moves neither and
  `runner-appname-legendary-leading-empty` is unchanged. An empty part between the word and the name no longer hides
  the name (legendary `install '' app-legendary` was empty, gog `launch '' id app-gog` was `id`). A nile call whose
  only non-empty part is its command word, such as `['install', '']`, now names that word, as the TS did for
  `['install']`; noted in the delta, not filed.
- TS: nothing to fix. The `files:` lines above name commandRunner.ts, deleted in 88.2-24 (`686537757`). The only live
  caller, `runnerAdapter.ts` `callRunner`, has sent `commandParts.filter(Boolean)` since 88.2-16 (`3945ff6ac`), so no
  live call reaches Rust with an empty part and the twin's behaviour does not change. runnerAdapter.ts is
  byte-identical. A new runnerAdapter.test.ts case pins `['install', 'app-nile', '']` reaching the invoke as
  `['install', 'app-nile']`. With the adapter's filter removed it and the existing `drops empty command parts` test
  both failed (`2 failed, 35 passed, 37 total`); restored from a scratchpad copy, `37 passed, 37 total`.
- Golden and delta. In `runner-appname-nile-trailing-empty`, calls.json (the `abort.create` and `abort.remove` ids
  and the `errorHandler` appName, `0.4242`/empty to `app-nile`), spawns.json (`track.key`) and logFrames.json (a
  `Game Output:` frame, rotate false) were re-recorded by hand, to the values `runner-appname-nile-install` recorded
  for the same runner and app. A hand re-record because the TS recorders were deleted in 88.2-24 and it is one call
  in one case. The other five files of the case, cases.json and every other case are as the TS wrote them. The
  delta is `app-name-from-filtered-parts`, and `the_filtered_app_name_delta_moves_one_recorded_call` re-derives it
  through a test-local finder (no gamelib_launch call): exactly 1 call in 1 case moves (empty to `app-nile`), and the
  re-recorded files agree with it.
- RED at HEAD (golden and pins in place, rule not yet changed):
  - `--lib runner::call_runner`: `FAILED. 26 passed; 1 failed`, `the_app_name_is_read_from_the_non_empty_parts`.
  - `--test golden_runner`: `FAILED. 28 passed; 1 failed`, `golden_runner_replays_every_case`
    (`runner-appname-nile-trailing-empty: spawn 0 tracked as Some(("nile", "<random>")), want ("nile", "app-nile")`).
- GREEN: `ok. 27 passed` and `ok. 29 passed`.
- Guard mutation: with the empty-part skip removed from `app_name_from_command_parts`, the same two lines came back
  (`FAILED. 26 passed; 1 failed` and `FAILED. 28 passed; 1 failed`, the same tests and message). Restored from a
  scratchpad copy: `ok. 27 passed` and `ok. 29 passed`.
- Run on this Windows host, all green: `cargo test -p gamelib-launch` (26 ok lines, 0 failed; lib 230, golden_runner
  29), rustfmt, clippy 1.99.1 (0 warning or error lines), the two-space LF JSON round-trip over the four edited JSON
  files (4 of 4), runnerAdapter.test.ts (`37 passed, 37 total`), commandRunnerPortComplete (`317 skipped, 22 passed,
  339 total`), codecheck, eslint and prettier over runnerAdapter.test.ts.
- Owed, not observed here: runner_real.rs, script_real.rs and spawn_async_real.rs run 0 tests on Windows, so they
  are owed to rust-test.yml on ubuntu-latest and macos-latest. The golden replay itself ran here.
