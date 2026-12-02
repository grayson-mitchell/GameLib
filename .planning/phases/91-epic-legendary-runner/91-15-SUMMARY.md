---
phase: 91-epic-legendary-runner
plan: 15
subsystem: testing
tags: [legendary, epic, rust, repair, uninstall, import, sync-saves, egl-sync, install-path, golden-flows]

requires:
  - phase: 91-14
    provides: LegendaryGame install and update ops, the game module, golden_flows_install.rs and its replay rig
  - phase: 91-13
    provides: run_legendary, LegendaryRunner, ScriptedRunner, library::get_install_info
  - phase: 91-12
    provides: library::game_info and install_state, disk::third_party::remove_installed_game
  - phase: 91-09
    provides: golden/flows (69 cases) and golden/library_runner (the four changeGameInstallPath cases)
provides:
  - "gamelib-legendary/src/game/{repair,uninstall,import,sync_saves,egl_sync}.rs and library::change_install_path: the remaining legendary command flows as crate ops legendary_repair, legendary_uninstall, legendary_force_uninstall, legendary_import, legendary_sync_saves, legendary_egl_sync and legendary_change_install_path (all in CLI_ONLY_OPS, sorted)"
  - "tests/golden_flows_other.rs: the replay of the other 36 golden/flows cases and the four golden/library_runner changeGameInstallPath cases through the scripted runner, and the assertion that it and golden_flows_install.rs cover the manifest once"
  - "golden/flows/deltas.json: uninstall-post-steps-run-in-ts, import-post-steps-run-in-ts, legendary-run-failure-is-a-start-failure, legendary-thrown-validation-is-bad-args (mirrored in the TS oracle's DELTAS)"
  - "five quirk todos with the three triage keys"
affects: [91-16, 91-17, 91-19, 91-20, 91.1]

actuals:
  tokens: 31000
  tasks: 2
  commits: 3
plan_head_before: 4fc8927d7ca37b6e5c8c7400534b2a08c4db2c13
plan_head_after: bb16d2264d793e10a88b79dfb885a3c5cc1de8e9

tech-stack:
  added: []
  patterns:
    - "a flow answers the TS ExecResult as the op's JSON ({stdout, stderr, error?, abort?}, never the runner's fullCommand) through game::exec_value; a flow whose TS answer was a string (syncSaves, toggleGamesSync) answers a JSON string"
    - "a TS object-literal parameter (the sync-saves arg) is built with JS key semantics: a repeated key keeps its first place and takes the last value"
    - "a log line that would carry a path the caller named (the import folder, the EGL wine prefix) goes through game::scrub, which replaces it with <path>; the answer keeps the original text"
    - "a replay that must abort mid-delivery waits on ScriptedRunner::held_runs (the first piece is out) instead of on the call being recorded, so the aborted result's stderr is deterministic"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/game/repair.rs
    - src-tauri/crates/gamelib-legendary/src/game/uninstall.rs
    - src-tauri/crates/gamelib-legendary/src/game/import.rs
    - src-tauri/crates/gamelib-legendary/src/game/sync_saves.rs
    - src-tauri/crates/gamelib-legendary/src/game/egl_sync.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs
    - .planning/todos/pending/2026-12-02-legendary-sync-saves-arg-can-name-any-legendary-flag.md
    - .planning/todos/pending/2026-12-02-legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error.md
    - .planning/todos/pending/2026-12-02-legendary-import-adds-shortcuts-for-a-failed-import-and-answers-an-empty-error.md
    - .planning/todos/pending/2026-12-02-legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure.md
    - .planning/todos/pending/2026-12-02-legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it.md
  modified:
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/game/mod.rs
    - src-tauri/crates/gamelib-legendary/src/library.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts

key-decisions:
  - "All seven ops are in CLI_ONLY_OPS (the plan's acceptance); their native channels are 91.1 (D-16, D-22), so lib.rs's OPS stays the install and update pair 91-19 reads"
  - "Ops take the runner host last and a deny_unknown_fields argument struct; arguments legendary could misread (an app name that starts with '-', a platform outside Win32/Windows/Mac, a path that is not absolute, text over 4096 characters or with a NUL, a sync-saves arg over 64 characters) answer <op>:bad-args before anything runs; a TS zod throw (the relative sync-saves path) is the same text (legendary-thrown-validation-is-bad-args)"
  - "A sync-saves arg of 'subcommand' or 'appName' is refused: in the TS it replaced the command's own keys and the spawn rejected the non-string word; Rust has no such object, so it refuses up front (todo filed)"
  - "uninstall's and import's TS post-steps stay in the TS caller (deltas uninstall-post-steps-run-in-ts, import-post-steps-run-in-ts); the import replay loads the game's info after the call because the caller's addShortcuts is what loaded it into the library state the golden records"
  - "Rust rejects nothing after a run, so the one golden the TS rejected after the run (forceUninstall) is replayed as a run that cannot start: no binary resolves, the runner is never reached, no refresh is sent, and the line names installed.json and the fixed start-failure text (legendary-run-failure-is-a-start-failure)"
  - "A log line that could name a path the caller gave (the import folder, the EGL wine prefix) carries <path> in its place; the result the op answers is legendary's text unchanged"
  - "LegendaryPaths gained egl_manifests_dir (the fixed Windows folder) so the replay can point it into the profile; ScriptedRunner gained held_runs so an abort lands after the first piece"

patterns-established:
  - "Pattern: one replay file per half of a golden slice, each reading the other's floor from its source and asserting the two partitions union to the manifest (the_two_replays_cover_the_manifest_once)"
  - "Pattern: planted-mismatch checks per comparison, then a source mutation per op (six, all caught) to prove the replay fails when the code is wrong"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "repair, uninstall, import, syncSaves, forceUninstall and toggleGamesSync replay in Rust (36 golden/flows cases) and the four golden/library_runner changeGameInstallPath cases through the scripted runner: argv, env, abort ids (the app name; toggle-sync), log message prefixes and writers, observes, renderer messages, log lines, the result or refusal, third-party-installed.json, the library state, the abort ids and the Windows manifests folder probes equal the TS, except what the four deltas name"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_flows_other.rs ('golden flows other: compared 36 floor 36'; 'golden library_runner change path: compared 4 floor 4'; planted mismatches fail the replay; six source mutations (the refresh message, the import join, the sync-saves repeated key, the lowercase stderr check, the installed record's path, the uninstall argv) each failed it)"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden_flows_install.rs and golden_flows_other.rs together compare every golden/flows case exactly once"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_flows_other.rs#the_two_replays_cover_the_manifest_once (36 + 33 == 69 == MANIFEST, disjoint, union equals the files on disk, the install file's own floor read from its source)"
        status: pass
    human_judgment: false
  - id: D3
    description: "T-91-34: nothing in these flows deletes a game file from Rust; uninstall passes legendary the app name only (uninstall <app> -y) and legendary deletes its own recorded install"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_flows_other.rs#an_uninstall_deletes_nothing_from_rust (a file under the profile survives; the one runner call is [uninstall, <app>, -y])"
        status: pass
    human_judgment: false
  - id: D4
    description: "Ops refuse arguments legendary would misread with the fixed <op>:bad-args, and nothing reaches the runner"
    verification:
      - kind: unit
        ref: "golden_flows_other.rs#the_ops_refuse_arguments_legendary_would_misread (20 refusals and the missing host, runner calls empty); #a_max_workers_that_is_not_a_positive_integer_fails_the_repair"
        status: pass
    human_judgment: false
  - id: D5
    description: "D-15: the copied quirks are filed as todos with the three triage keys"
    verification:
      - kind: unit
        ref: ".planning/todos/todo-frontmatter-gate.py via pnpm planning-gates (12/12)"
        status: pass
    human_judgment: false
  - id: D6
    description: "A real legendary run of any of these flows (a real repair, uninstall, import, sync-saves, EGL sync or move) through the crate is not exercised: CI never runs the real legendary (D-28), and nothing routes to these ops in 91 (their channels are 91.1)"
    verification: []
    human_judgment: true
    rationale: "The scripted runner replays recorded and synthetic transcripts and the argv is held to golden/argv, but a live run through the crate, and the Windows manifests folder on a real Windows host, are owed to 91.1 or the phase's human UAT."

duration: "about 13 min by the machine clock (start 04:17:56Z, last commit before 04:30Z)"
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 15: Remaining legendary command flows as Rust crate ops Summary

Repair, uninstall, force-uninstall, import, sync-saves, EGL sync and the install-path change are Rust crate ops in `gamelib-legendary`, each replaying its recorded `golden/flows` and `golden/library_runner` cases through the scripted runner with argv, env, abort ids, log targets, renderer messages, logs, file effects and results equal to the TypeScript.

## Accomplishments

- Tracer: `game::repair::repair` and `legendary_repair` (settings flags, `repair` log writer, abort id the app name, the `Failed to repair` log) replay the capture-title case end to end through the scripted runner; every repair case followed, and a source mutation of the abort id failed the replay.
- `game::uninstall`: a third-party title leaves `third-party-installed.json` and answers the empty result; any other runs `uninstall <app> -y` under the app name's abort id, marks the title not installed in the Rust library when the run neither failed nor aborted, and sends `refreshLibrary` for every outcome. Rust passes only the app name and deletes nothing (T-91-34, tested). `force_uninstall` runs `-y --keep-files` and refreshes.
- `game::import`: the `^.*ERROR:.*$` lines of stderr are appended to the error with no separator (JS line terminators, including U+2028 and U+2029), and `error` is always set; the log line scrubs the folder path.
- `game::sync_saves`: no path answers `No path provided.`; otherwise the observed run's whole output is the answer. `arg` is built as the TS object-literal key (first place, last value), so an `arg` of `--save-path` or `-y` merges and a word with no dash is dropped.
- `game::egl_sync`: the Windows manifests folder is created first, then `unlink` or `--enable-sync` (with `--egl-wine-prefix` off Windows; a non-absolute prefix answers `Error`), the stderr `ERROR`/`error` check, and `<stdout> - <stderr>` on success.
- `library::change_install_path`: the library entry and installed record take the path (a warning for each that is missing), then `move <app> <dirname(newPath)> --skip-move` runs under the app name's abort id.
- `golden_flows_other.rs` (14 tests): 36 flows cases, the four change-path cases, planted-mismatch checks for every comparison, argument refusals, and the manifest-coverage assertion against `golden_flows_install.rs`.

## Task Commits

1. Task 1 (tracer): `5810c1614` feat(91-15): tracer, legendary_repair replays golden/flows repair through the scripted runner
2. Task 2: `a5f645b8a` feat(91-15): uninstall, force-uninstall, import, sync-saves, EGL sync and the install-path change as legendary ops
3. Quirk todos: `bb16d2264` docs(91-15): file the copied command-flow quirks as todos

Tracer gate: the tracer's `<verify>` (repair replay tests, clippy, fmt) was re-run end to end before expansion (tracer verified end-to-end, expanding).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] The TS oracle's DELTAS and golden_flows_install.rs's key assertion had to change with deltas.json**
- **Found during:** Task 2
- **Issue:** `flows.oracle.test.ts` compares `deltas.json` to its `DELTAS` object exactly, and `golden_flows_install.rs` asserted the file's keys were exactly the three it knew; adding the plan's two post-steps keys (and the two this replay needs) broke both.
- **Fix:** the four texts are in `deltas.json` and mirrored in the oracle's `DELTAS` (jest: 74 passed); the install test now asserts its three keys are present instead of the whole key list.
- **Files modified:** `tests/fixtures/golden/flows/deltas.json`, `src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts`, `tests/golden_flows_install.rs`
- **Commit:** a5f645b8a

**2. [Rule 3 - Blocking] Two test seams the replay needed**
- **Found during:** Task 2
- **Issue:** the Windows `toggleGamesSync` cases create a fixed `C:\ProgramData\...` folder, which a test cannot be allowed to touch; and an aborted `repair`/`uninstall` replay raced the first delivered piece (the call is recorded before the first piece is delivered), so the aborted result's stderr was empty instead of the golden's.
- **Fix:** `LegendaryPaths.egl_manifests_dir` (the fixed Windows path by default, pointed into the profile by the replay) and `ScriptedRunner::held_runs` (the abort waits for the held first piece). No production behaviour changes.
- **Files modified:** `src/ctx.rs`, `src/testing.rs`
- **Commit:** a5f645b8a

**3. [Rule 2 - Missing critical] Log lines scrub the path the caller named**
- **Found during:** Task 2
- **Issue:** `Failed to import <app>: <error>` and the EGL sync's stdout/stderr lines carry legendary's own text, which names the folder or wine prefix it was given (the goldens hold `<SCRATCH>` stand-ins); Prohibition 1 keeps a path out of `gamelib.log`.
- **Fix:** `game::scrub` replaces the named path with `<path>` in the log line only (a wine prefix only; `unlink` and `windows` are words, not paths). The answer to the caller keeps legendary's text.
- **Files modified:** `src/game/mod.rs`, `src/game/import.rs`, `src/game/egl_sync.rs`
- **Commit:** a5f645b8a

**4. [Rule 2 - Missing critical] A sync-saves `arg` that replaces the command's own keys is refused**
- **Found during:** Task 2
- **Issue:** the TS wrote `[arg]: true` into an object that already held `subcommand` and `appName`; an `arg` of either replaced them and the spawn rejected the non-string word. Rust has no such object and would have passed the word through as a dropped parameter, quietly changing a rejection into a run.
- **Fix:** `<op>:bad-args` for those two words (named in `legendary-thrown-validation-is-bad-args`), plus the 64-character and NUL bounds. Filed with the `arg` todo.
- **Files modified:** `src/game/sync_saves.rs`, `src/lib.rs`
- **Commit:** a5f645b8a

**Total deviations:** 4 auto-fixed (2 Rule 3, 2 Rule 2). **Impact:** none on the plan's goal; two are test seams, two are hardening the plan's threat model asks for.

## Replay differences (golden/flows/deltas.json)

- `uninstall-post-steps-run-in-ts`: the replay drops the `shortcuts_remove` and `shortcuts_steam_remove` rust invocations (the TS caller keeps them until 91.1).
- `import-post-steps-run-in-ts`: the replay drops `shortcuts_add` and, because the caller's `addShortcuts` is what loaded the game's info into the library state the golden records, loads it after the call before comparing the state.
- `legendary-run-failure-is-a-start-failure`: the `forceUninstall` case the TS rejected after the run is replayed as a run that cannot start (no binary resolves); the runner call is not compared and the log line is `Error reading installed.json, could not complete operation: runner binary not found`.
- `legendary-thrown-validation-is-bad-args`: the relative-path `syncSaves` the TS threw a zod error for answers `legendary_sync_saves:bad-args`.

## Copied quirks (D-15), filed

- `2026-12-02-legendary-sync-saves-arg-can-name-any-legendary-flag.md`
- `2026-12-02-legendary-force-uninstall-logs-a-runner-failure-as-an-installed-json-read-error.md`
- `2026-12-02-legendary-import-adds-shortcuts-for-a-failed-import-and-answers-an-empty-error.md`
- `2026-12-02-legendary-egl-sync-treats-the-word-error-in-stderr-as-a-failure.md`
- `2026-12-02-legendary-uninstall-of-a-title-never-loaded-rejects-after-legendary-removed-it.md` (found reading the port; not a golden case)

The third-party list's last-entry removal (`uninstall` of an app not listed) was already filed by 91-12.

## Issues Encountered

None open. One replay bug of my own: a planted mismatch for the Windows "folder already present" case flipped the probe's answer, which is an input to the replay, not an output, so the edit stayed self-consistent and passed; the plant now adds an `mkdirSync` probe while the answer stays true.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model (T-91-34 mitigated and tested, T-91-35 accepted for parity and filed, T-91-SC no new package).

## Next Phase Readiness

91-16 (move install) can use `library::change_install_path` (its `legendary_move_install` calls the runner-agnostic move port, then this); 91-19 and 91-20 are unaffected (OPS is still install and update). The seven ops here are CLI-only until 91.1 gives them app channels and wires `ManagerHooks`, the shortcut post-steps and the native `egsSync` channel.

## Self-Check: PASSED

- Files: `game/{repair,uninstall,import,sync_saves,egl_sync}.rs`, `tests/golden_flows_other.rs`, the five todos and `deltas.json` exist.
- Commits `5810c1614`, `a5f645b8a`, `bb16d2264` are ancestors of HEAD.
- `cargo test -p gamelib-legendary --features testing` passes (all test binaries), `golden flows install: compared 33 floor 33` and `golden flows other: compared 36 floor 36`, `cargo clippy -p gamelib-legendary -p gamelib-legendary-cli --all-targets --features testing -- -D warnings` and `cargo fmt --check` are clean, `pnpm planning-gates` 12/12, the TS flows oracle 74 passed, `grep -rn 'process::Command' src` finds nothing.
