---
phase: 91-epic-legendary-runner
plan: 14
subsystem: testing
tags: [legendary, epic, rust, install, update, progress, sidecar-frame, third-party-installer, golden-flows, stub-binary, shutdown]

requires:
  - phase: 91-13
    provides: LegendaryRunner and run_legendary, library::get_install_info, ScriptedRunner, the stub rig (tests/common)
  - phase: 91-12
    provides: the Rust library readers (game_info), LegendaryCtx::log, disk::third_party
  - phase: 91-11
    provides: command.rs (the argv builder) and parse::progress (the chunk-for-chunk progress parser)
  - phase: 91-09
    provides: golden/flows (69 cases, 33 of them install and update) and its seeds
  - phase: 88.2
    provides: gamelib_launch::runner::call_runner, run_abort and the spawn-async port
provides:
  - "gamelib-legendary/src/game/{mod,install,update}.rs: LegendaryGame.install, installEA, installUbisoft and update up to their result, as crate ops legendary_install and legendary_update (in OPS, the D-12 shim targets of 91-19)"
  - "gamelib-legendary/src/progress_sink.rs: the run's OutputSink; each chunk through the per-app ProgressState held in LegendaryCtx, each emit a progressUpdate renderer message plus a legendaryProgress frame to the sidecar"
  - "ctx.rs: ThirdPartyInstaller seam (production LaunchInstaller: the engine Fetch download and gamelib-launch's spawn-async run), per-app ProgressStates"
  - "testing.rs: ScriptedInstaller, RunnerScriptStep subcommand matching and inline synthetic transcripts"
  - "tests/golden_flows_install.rs (33 cases), tests/flows_stub.rs (4 stub tests), tests/shutdown_install_stub.rs; golden/flows/deltas.json legendary-error-fixed-text and legendary-bus-events-are-sidecar-frames; seven quirk todos"
affects: [91-15, 91-16, 91-17, 91-19, 91-20, 91.1, 93]

actuals:
  tokens: 30000
  tasks: 3
  commits: 3
plan_head_before: 8d13be3c88919dbed67c61ae5b4b64a9e3a3e451
plan_head_after: e68b07ae2a860a7a2dc1476a3af4de2dc98d6290

tech-stack:
  added: []
  patterns:
    - "an install or update run is observed (never joined) under the app name's abort id, with the run's OutputSink doing the parsing and the sending; the crate emits through the engine's FrontendEmitter and EngineUi, headless drops the sidecar frame"
    - "a third-party installer is one small seam (download, run) so the replay scripts it and production is the engine Fetch plus the launch crate's Helper-class spawn"
    - "a replay maps a golden's JS-error text to a fixed category in one named function (expected_error, expected_log), each rule listed in deltas.json"
    - "a test that cancels the process-wide shutdown token is its own binary (a cancelled token cannot be reset); the in-binary shutdown test uses a context-local token and ends the stub by its abort id"

key-files:
  created:
    - src-tauri/crates/gamelib-legendary/src/game/mod.rs
    - src-tauri/crates/gamelib-legendary/src/game/install.rs
    - src-tauri/crates/gamelib-legendary/src/game/update.rs
    - src-tauri/crates/gamelib-legendary/src/progress_sink.rs
    - src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs
    - src-tauri/crates/gamelib-legendary/tests/flows_stub.rs
    - src-tauri/crates/gamelib-legendary/tests/shutdown_install_stub.rs
    - .planning/todos/pending/2026-12-02-legendary-install-memory-error-retry-never-runs-on-a-failing-exit.md
    - .planning/todos/pending/2026-12-02-legendary-install-retry-run-has-no-log-message-prefix.md
    - .planning/todos/pending/2026-12-02-legendary-third-party-install-records-the-title-whatever-the-installer-did.md
    - .planning/todos/pending/2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md
    - .planning/todos/pending/2026-12-02-legendary-update-abort-answers-done.md
    - .planning/todos/pending/2026-12-02-legendary-update-stays-updating-when-the-install-info-throws.md
    - .planning/todos/pending/2026-12-02-legendary-second-install-of-an-app-in-flight-overwrites-the-abort-entry.md
  modified:
    - src-tauri/crates/gamelib-legendary/src/lib.rs
    - src-tauri/crates/gamelib-legendary/src/ctx.rs
    - src-tauri/crates/gamelib-legendary/src/testing.rs
    - src-tauri/crates/gamelib-legendary/tests/common/mod.rs
    - src-tauri/crates/gamelib-legendary/tests/scaffold.rs
    - src-tauri/crates/gamelib-legendary/tests/fixtures/golden/flows/deltas.json
    - src-tauri/crates/gamelib-legendary-cli/src/main.rs
    - src/backend/storeManagers/legendary/__tests__/oracle/flows.oracle.test.ts

key-decisions:
  - "legendary_install and legendary_update are in OPS (app-channel ops); their rustInvoke channels and the sidecar shims are 91-19 and 91-20, so this crate's lib.rs is not touched again by them"
  - "A failed EA or Ubisoft installer download answers { status: 'error', error: '<FetchError text>' } (failed-to-get-headers) and logs 'Downloader: failed to download the installer (<category>)' under the DownloadManager prefix: the TS text came from a JS error object and the TS line named the URL (legendary-error-fixed-text)"
  - "update sends gameStatusUpdate to the renderer only; the backend bus gameStatusUpdate has one listener at HEAD, in engineWineResolvers.test.ts (grep count 1), so it is not sent as a frame (legendary-bus-events-are-sidecar-frames)"
  - "An install or update that the TS would have rejected answers an Err text: legendary_<op>:failed (a maxWorkers that is not a positive integer, a metadata file the TS threw on), the thrown install-info message, or legendary_install:could-not-start for an installer that could not start; never an OS text or a path"
  - "legendary_install refuses an argument legendary would misread as <op>:bad-args before anything runs: an app name or SDL tag that starts with '-', an empty tag, a platform outside Win32/Windows/Mac, a path with no root (Rule 2)"
  - "The progress state stays per app in LegendaryCtx across runs, as the TS game instance holds it; the parser quirks that follow are 91-07's todos, not re-filed"

patterns-established:
  - "Pattern: a replay drops the TS-caller steps a delta names and compares everything else; the post-steps delta now also names the two log lines the steps write (macArch: ... and the shortcuts warning), mirrored in the TS oracle's DELTAS because the jest test compares deltas.json to that object exactly"
  - "Pattern: scripted transcripts can be matched by subcommand (the TS oracle's parts[0] === sub) and can be inline synthetic ones, so the replay needs no committed copy of an exit-0 MemoryError run"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "golden/flows install and update replay in Rust through the scripted runner and a scripted installer: the result, every runner call (argv, runner, env, abort id, log message prefix, log writers, observes), the renderer messages, the log lines, the install store, the library state, third-party-installed.json, the installer run and download, the Epic status asks and the abort ids equal the TS, except what the three deltas name"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-legendary/tests/golden_flows_install.rs ('golden flows install: compared 33 floor 33'; 19 planted mismatches in the tracer case and 10 in the MemoryError, EA code 3, EA macOS, update abort and download-failing cases all fail the replay; mutating the frame send and the retry's message prefix in the production code failed 13 cases)"
        status: pass
    human_judgment: false
  - id: D2
    description: "D-14 progress: each parser emit is the progressUpdate message with the TS GameStatus payload and, one for one, a legendaryProgress frame with the same payload through EngineUi::send_to_sidecar; each recorded progressUpdate-<app> bus entry equals one frame in order"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "golden_flows_install.rs#tracer_replays_an_install_of_the_capture_title and every_golden_flows_install_and_update_case_replays (the frames are compared to the golden bus); flows_stub.rs#install_streams_progress (real process: at least one update, frames == updates)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The MemoryError retry: a run that prints MemoryError: and exits 0 is run again with --max-shared-memory 5000 and no message prefix; a failing exit never retries (the runner replaces stderr)"
    verification:
      - kind: unit
        ref: "golden_flows_install.rs (flows--install--memory-error-retries-with-max-shared-memory: two runs, the second with the flag; flows--install--memory-error-on-a-non-zero-exit-never-retries: one run)"
        status: pass
    human_judgment: false
  - id: D4
    description: "EA and Ubisoft: the installer is downloaded through the engine Fetch to <toolsPath>/redist/legendary when absent, run on Windows (exit 3 answers abort), and the title is recorded on every OS; any other third-party app logs and answers error"
    verification:
      - kind: unit
        ref: "golden_flows_install.rs (the ten EA and Ubisoft cases incl. exit code 3 abort and the macOS third-party file bytes; the_production_installer_downloads_through_the_engine_fetch_and_records_the_title; the_production_installer_runs_the_program_and_answers_its_exit_code)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Spec-less edge (idempotency, explicit): a second legendary_install for an app whose install is in flight is not joined (observe true) and both runs carry the app name as abort id, so one cancel ends the run the abort table holds (the later one) and the first keeps running (Pitfall 6)"
    verification:
      - kind: integration
        ref: "tests/flows_stub.rs#install_twice_not_joined (two stub spawns, one run_abort ends one, the survivor stays alive, a second run_abort finds nothing)"
        status: pass
    human_judgment: false
  - id: D6
    description: "Spec-less edge (concurrency, explicit): an install interrupted by run_abort(<app>) answers { status: 'abort' } and leaves no legendary process; an install in flight at shutdown holds its guarded registrant and answers within the drain budget, and under the process-wide token the stub is gone"
    verification:
      - kind: integration
        ref: "flows_stub.rs#install_cancel_aborts and #shutdown_install_in_flight; shutdown_install_stub.rs#shutdown_an_install_in_flight_ends_with_the_token_and_leaves_no_orphan (pid no longer alive)"
        status: pass
    human_judgment: false
  - id: D7
    description: "D-15: the copied quirks are filed as todos with the three triage keys"
    verification:
      - kind: unit
        ref: ".planning/todos/todo-frontmatter-gate.py via pnpm planning-gates (12/12, 108 pending todos)"
        status: pass
    human_judgment: false
  - id: D8
    description: "The first real legendary install through the crate (real argv acceptance, real output, the TS stall watchdog fed by the legendaryProgress frame) is not exercised: CI never runs the real legendary (D-28), and the frame's schema and listener are 91-19 and 91-20"
    verification: []
    human_judgment: true
    rationale: "The stub replays real recorded transcripts and the argv is held to golden/argv, but a live install through the crate, and the watchdog seeing the frame, are live steps owed to 91-19, 91-20 or the phase's human UAT."
  - id: D9
    description: "T-91-32: the EA and Ubisoft installers are downloaded over their fixed HTTPS URLs through the engine Fetch and run unchecked on Windows; the production download against the real CDNs is not run"
    verification: []
    human_judgment: true
    rationale: "Accepted for parity (no check existed in the TS); the production seam is proved against a fake Fetch and a real child, not the vendors' servers. The todo 2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked records the decision owed."

duration: "about 11 min by the machine clock (start 03:58:59Z, the last task commit before 04:10Z)"
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 14: Legendary install and update as Rust crate ops Summary

**`legendary_install` and `legendary_update` ported to the crate with their progress stream (renderer message plus a `legendaryProgress` sidecar frame), the MemoryError retry, abort and error handling and the EA and Ubisoft installers, equal to the TypeScript for all 33 recorded golden/flows cases and proven on a real process for streaming, cancel, a second install of the same app and shutdown**

## Performance

- **Duration:** about 11 min by the machine clock (start 03:58:59Z)
- **Tasks:** 3 (the first a tracer)
- **Commits:** 3 task commits (plus this summary and the state commit)

## Accomplishments

- **The ops.** `game::install::install` ports `LegendaryGame.install`, `installEA` and `installUbisoft`: game info from the Rust library, the three settings from `global_settings`, the install info (91-13), the argv from `command.rs`, the `install` log writer (`disableLogs`), abort id = the app name, `observe: true`, the `MemoryError:` retry with `--max-shared-memory 5000` and no message prefix, `abort`, an error logged unless it names a signal, `done`. `game::update::update` sends `gameStatusUpdate` `updating` then `done`, runs `update <app> -y --skip-sdl` and answers `done` or `error`. Both are in `OPS`; the TS shortcuts and macOS post-steps stay in the TS caller until 91.1 (the golden delta names them).
- **Progress (D-14).** `ProgressSink` is the run's `OutputSink`: each chunk goes through the app's `ProgressState` held in `LegendaryCtx`, and each emit writes the `Progress for <title>: ...` line, sends the `progressUpdate` renderer message with the TS payload, and sends the same payload as a `legendaryProgress` frame through `EngineUi::send_to_sidecar` (dropped headless), so the TS stall watchdog still sees progress until 93.
- **Third-party titles.** A `ThirdPartyInstaller` seam: production `LaunchInstaller` downloads through the engine `Fetch` (`.part` then rename) to `<toolsPath>/redist/legendary` and runs the installer through `gamelib-launch`'s spawn-async port (Helper class); the replay scripts it. Exit code 3 answers `abort`; every OS records the title with `third_party::add_installed_game`; any other third-party app logs and answers `error`.
- **Replay.** `tests/golden_flows_install.rs` replays all 33 install and update cases (`compared 33 floor 33`): result, runner calls, renderer messages, sidecar frames, log lines, install store, library state, `third-party-installed.json`, the installer run and download, the Epic asks and the abort ids, with 29 planted mismatches proving each comparison can fail.
- **Stub proofs.** Against `gamelib-legendary-stub` through the real `call_runner`: progress streams to the renderer and the sidecar, a cancel ends a held install and the process is gone, a second install of the same app is not joined (two spawns, one cancel ends one), and an install in flight at shutdown answers inside the drain budget; under the process-wide token the stub is gone.

## Task Commits

1. **Task 1 (tracer): the install and update ops, the progress sink and the replay** - `9ff6f5acc`
2. **Task 2: the copied quirks filed as todos** - `a3a014d60`
3. **Task 3: install on the stub binary** - `e68b07ae2`

The tracer gate: the tracer replay passed, clippy and fmt clean, `Tracer verified end-to-end - expanding` (HUMAN_VERIFY_MODE end-of-phase with an automated-only `<verify>`: re-run, no checkpoint).

## Deviations from Plan

### Auto-fixed Issues

**1. [Process] Task 1's commit carries the whole of the production code and the whole replay**
- **Found during:** Task 2
- **Issue:** install, update, the sink, the installer seam and the replay harness share `lib.rs`, `ctx.rs`, `game/mod.rs`, `testing.rs` and one test file, so the tracer commit holds the Task 2 branches too; Task 2's commit is the todos. Every Task 2 acceptance criterion (33 compared, the MemoryError case, EA code 3, EA macOS file bytes) is met by the tests of commit one.
- **Impact:** none on behaviour; the tracer gate ran on the whole.
- **Commit:** `9ff6f5acc`

**2. [Rule 3 - Blocking] Files outside the plan's list**
- **Found during:** Task 1 and 3
- **Issue:** adding the ops to `OPS` fails `tests/scaffold.rs` (`OPS.is_empty()`); the CLI must append the runner host to the two new ops; the stub tests need an engine with a recording emitter and UI; `golden/flows/deltas.json` and the TS oracle's `DELTAS` must stay equal (the jest test compares them exactly); a cancelled global token cannot be reset, so the shutdown test is its own binary (as 91-13 found).
- **Fix:** `tests/scaffold.rs`, `gamelib-legendary-cli/src/main.rs` (`RUNNER_OPS`), `tests/common/mod.rs` (`Rig::wired`), `tests/shutdown_install_stub.rs`, `flows.oracle.test.ts` (the DELTAS mirror, prettier and eslint clean, the 74-test oracle passes in compare mode).
- **Commits:** `9ff6f5acc`, `e68b07ae2`

**3. [Rule 1 - Plan fact wrong] The post-steps delta did not name two log lines**
- **Found during:** Task 1 (two cases had a tenth golden log line)
- **Issue:** the TS post-steps also log `macArch: <app> native build is 64-bit` and the `Could not add shortcuts for <app> ...` warning; the delta listed the rust call, `processCalls`, the `pushGameToLibrary` message, the state and store writes but not these lines.
- **Fix:** the delta text names them and the replay drops them; the key text is changed identically in `deltas.json` and the TS `DELTAS`.
- **Commit:** `9ff6f5acc`

**4. [Scope] Three delta keys, not one new one**
- **Issue:** besides `legendary-error-fixed-text` the replay needs `legendary-bus-events-are-sidecar-frames` (the bus `progressUpdate-<app>` equals one frame each, the bus `gameStatusUpdate` is not sent). Both are in `deltas.json` and mirrored in the TS oracle.
- **Commit:** `9ff6f5acc`

**5. [Rule 2 - Missing critical functionality] `legendary_install` validates what reaches legendary's command line**
- **Issue:** the TS `InstallArgs` are bare strings from the renderer queue; a leading `-` in the app name or an SDL tag would be read by legendary as an option.
- **Fix:** `<op>:bad-args` for such a name or tag, an empty tag, a platform outside `Win32|Windows|Mac` (`LegendaryPlatform`), a path with no root (`Path`), or an unknown key; the checks run before anything is run (the TS parsed them after the install info, an ordering that only differs for invalid input).
- **Commit:** `9ff6f5acc`

**6. [Plan fact] Names and counts**
- The plan's `third_party::add` is `disk::third_party::add_installed_game`; golden/flows holds 33 install and update cases (27 install, 6 update), the plan's `>=12` holds with a floor of 33; the manifest's 69 cases include the 36 that 91-15 and 91-16 replay.

**Total deviations:** 6 (1 Rule 1, 1 Rule 2, 1 Rule 3, 3 scope or process). **Impact:** none on the plan's goal.

## Differences recorded in golden/flows/deltas.json

- `install-post-steps-run-in-ts` (existing, text extended): also drops the two post-step log lines.
- `legendary-error-fixed-text`: the failed installer download's result is `{ status: 'error', error: 'failed-to-get-headers' }` (TS: `Error: Failed to get headers`), and its log line `Downloader: failed to download the installer (failed-to-get-headers)` names no URL (TS: the URL and the JS error).
- `legendary-bus-events-are-sidecar-frames`: bus `progressUpdate-<app>` entries equal `legendaryProgress` frames; the bus `gameStatusUpdate` is not sent. Re-grep at HEAD: `on('gameStatusUpdate'` has 1 match, `src/backend/sidecar/__tests__/engineWineResolvers.test.ts:652`, a test.

## Copied quirks (D-15), filed

- `2026-12-02-legendary-install-memory-error-retry-never-runs-on-a-failing-exit.md` (medium)
- `2026-12-02-legendary-install-retry-run-has-no-log-message-prefix.md` (minor)
- `2026-12-02-legendary-third-party-install-records-the-title-whatever-the-installer-did.md` (medium)
- `2026-12-02-legendary-third-party-installer-is-downloaded-and-run-unchecked.md` (medium, `ready: human`)
- `2026-12-02-legendary-update-abort-answers-done.md` (minor)
- `2026-12-02-legendary-update-stays-updating-when-the-install-info-throws.md` (minor)
- `2026-12-02-legendary-second-install-of-an-app-in-flight-overwrites-the-abort-entry.md` (minor)

The progress state surviving across runs is already filed by 91-07 (`legendary-progress-state-carries-over-between-runs`, `legendary-progress-download-size-kept-across-runs`).

## Issues Encountered

- `npx` in the worktree triggered a `pnpm install` step once (a prepare hook ran); no tracked file changed.
- A mutation check left two production files mutated for one command because a `cd` failed in the restore chain; they were restored from the saved copies at once and the suite re-run green before any commit.
- `legendary_launch_options` still answers `install-info-not-cached` for an uncached title (91-13's open item): this plan does not own it, it belongs to the launch flow plans.

## Known Stubs

None.

## Threat Flags

None beyond the plan's threat model (T-91-31 mitigated by the abort-id and shutdown tests, T-91-32 accepted and filed, T-91-33 mitigated by the shell-originated frame; the strict schema is 91-20). New surface: the install op runs a downloaded executable on Windows (T-91-32, as the TS did).

## Next Phase Readiness

91-15 (the rest of the flows) and 91-19 and 91-20 (the `legendaryProgress` frame schema and listener, the install and update channels and shims) can use `game::install::install`, `game::update::update` and `ProgressSink`; the replay harness takes any flows case through `parse_label`/`run_call`. The ops are in `OPS`, so the shell wiring is the next plans' to add.

## Self-Check: PASSED

- Created files exist: game/{mod,install,update}.rs, progress_sink.rs, tests/{golden_flows_install,flows_stub,shutdown_install_stub}.rs and the seven todos.
- Commits `9ff6f5acc`, `a3a014d60`, `e68b07ae2` are ancestors of HEAD.
- Plan verification: `cargo test -p gamelib-legendary --features harness -p gamelib-legendary-cli` passes (all binaries), `cargo clippy -p gamelib-legendary --all-targets --features harness -- -D warnings` and `cargo fmt --check` pass, `pnpm planning-gates` 12/12, the flows oracle (74 tests) passes in compare mode, `npx prettier --check` and eslint pass over `flows.oracle.test.ts` and `deltas.json`, `cargo tree --workspace -i gamelib-legendary` lists only the CLI.
