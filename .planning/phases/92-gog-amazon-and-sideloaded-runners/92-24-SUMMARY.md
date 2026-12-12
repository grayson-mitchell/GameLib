---
phase: 92-gog-amazon-and-sideloaded-runners
plan: 24
subsystem: rust-port
tags: [rust, gog, launch, comet, redmod, golden, shutdown-contract, d-05, d-07, d-12a, d-13, d-14, d-17, d-20]
status: complete

requires:
  - phase: 92-gog-amazon-and-sideloaded-runners
    provides: "92-23 game::{send_game_status, log_writer}, game::uninstall::{installed_list, is_app}; 92-22 saves; 92-20 playtime; 92-17 auth; 92-16 setup::setup and elevation::ElevatedSpawn; 92-15 auth::credentials::get; 92-14 runner::{run_gogdl, resolve_comet_bin}; 92-13 command::{GogdlCommand::Launch, LaunchArgv}; 92-10 golden/launch (56 cases, quirks (a)-(d)); gamelib-launch builders::wine_flags::get_wine_flags_array"
provides:
  - "launch::{launch, LaunchRequest, LaunchOutcome, LaunchArguments}: GOGGame.launch in the TS order, gogdl as a SpawnClass::Game process; an exception is logged (general, then the game's own log twice) and answers launched false"
  - "launch::steps::{LaunchSteps, GamelibLaunchSteps, LaunchHosts, GameLogWriter, LaunchError, PrepareResult, WinePrepareResult, WineCommandRequest, CommandOutput, prefix_updated_hook, log_prefix_updated}: the legendary steps copied (Decision 1), the gog prepare hook (92-16 setup::setup, then `launching`)"
  - "launch::argv::{launch_argv, reconcile_known_fix, settle_known_fix, ArgvInputs, Resolved}: altExe > targetExe > known-fix exeOverride, `--` known-fix args dropped, 1423049311 -> 1597316373 with REDmod on"
  - "launch::comet::{start, Comet, CometSink, redact_secrets, COMET_ABORT_ID, COMET_STOP_BOUND}: comet as a Helper with a gog-comet registrant, skipped per the TS rules, stopped on every outcome"
  - "launch::redmod::{cyberpunk_mods, set_cyberpunk_mod_config, deploy, deploy_failed, Deploy}"
  - "CLI-only ops gog_cyberpunk_mods ([] -> string[]) and gog_set_cyberpunk_mod_config ([{enabled, modsToLoad}] -> null)"
  - "tests/launch_stub.rs (2), tests/golden_launch.rs (12: launch compared 56 floor 56), tests/launch_golden/mod.rs (the rig 92-26 extends for golden/hooks)"
  - "golden/launch/deltas.json: 7 keys (3 at parity, 4 fixes)"
affects: [92-25, 92-26, 92.1, 92.2]

actuals:
  tokens: 46500   # chars/4 over the added lines of the net diff in src-tauri/crates/gamelib-gog (186097 chars)
  tasks: 2
  # MEASURED: git rev-list --count cb74481bd4..HEAD is 8; seven are 92-24 commits and one (1ecb16f061, docs(spike-098)) is the concurrent session's. The docs commit follows.
  commits: 7
plan_head_before: cb74481bd469c65b60e4e3f2950cbb67a2ec1f72
plan_head_after: e471722b5f2ac0fa7130354a556b63c21a5ecb63

tech-stack:
  added: []
  patterns:
    - "A launch is a function over a LaunchSteps trait object: production is GamelibLaunchSteps over gamelib-launch, the replay is a scripted implementation that records each step in the TS shape; the two steps the TS ran for real (getWineFlagsArray, isUmuSupported) are the production ones inside the scripted steps"
    - "Comet runs in the launch's own future (tokio::select! beside the game's run, polled once at start so it spawns before the game), holds a gog-comet registrant while in flight, and is stopped through the abort table within COMET_STOP_BOUND: no detached task"
    - "A difference from the TS is one function of the replay (delta_*), one key of deltas.json and, for the four fixes, one commit; a case two keys name is rewritten by both"
    - "A run that cannot start is reproduced in the replay by removing the scripted bundled gogdl after the auth call: run_gogdl then answers its fixed RunError, which is the production way a rejected run shows"

key-files:
  created:
    - src-tauri/crates/gamelib-gog/src/launch/argv.rs
    - src-tauri/crates/gamelib-gog/src/launch/steps.rs
    - src-tauri/crates/gamelib-gog/src/launch/comet.rs
    - src-tauri/crates/gamelib-gog/src/launch/redmod.rs
    - src-tauri/crates/gamelib-gog/tests/launch_stub.rs
    - src-tauri/crates/gamelib-gog/tests/golden_launch.rs
    - src-tauri/crates/gamelib-gog/tests/launch_golden/mod.rs
  modified:
    - src-tauri/crates/gamelib-gog/src/launch/mod.rs
    - src-tauri/crates/gamelib-gog/src/auth/credentials.rs
    - src-tauri/crates/gamelib-gog/tests/fixtures/golden/launch/deltas.json

key-decisions:
  - "Assumption-delta 1 (Decision 1, steps copied): as planned, launch/steps.rs holds a copy of legendary's LaunchSteps/GamelibLaunchSteps/LaunchHosts and GameLogWriter, with the gog steps (no EOS overlay slot, GOG's prepare hook, getWineFlagsArray, wine path in the `win` variant, the REDmod wine and spawn calls); this crate has no legendary dependency"
  - "Assumption-delta 2 (Decision 2, comet through ctx.runner): as planned (SpawnClassArg::Helper, abort id gog-comet, no log_targets, CometSink writes the comet runner log, polled beside the game, registrant gog-comet, stop = abort_run awaited within COMET_STOP_BOUND). One addition: comet is polled once at start so its spawn (and whatever it printed at once) precedes the game's run and the `Launching Comet!` line, which is the order the golden's steps show"
  - "Assumption-delta 3 (Decision 3, REDmod ops): as planned, gog_cyberpunk_mods and gog_set_cyberpunk_mod_config are CLI-only; set_cyberpunk_mod_config writes the installed list, refreshes the library and pushes the game (pushGameToLibrary) itself, because the library refresh sends the mirror frame, not the renderer push"
  - "Assumption-delta 4 (Decision 4, tracer): as planned, the stub's case rides the game's settings env (GamesConfig enviromentOptions through the production setupEnvVars); the case is a synthetic clean exit written by the test, because the real launch-capture-title transcript exits 241 (the sandbox failure of the machine it was captured on)"
  - "The exception path lives in the crate, as legendary's does (launch answers {launched, rotated} and logs the throw), so 92-26's GogHooks adds no exception handling"
  - "The folder-missing prompt is awaited (the TS did not): a detached task is against the Rust shutdown contract, and the launch answers false either way; the funnel resets the status afterwards"
  - "The carry in CometSink is the tail that could still become the start of a token (a proper prefix of one), at most the longest token less one byte on a character boundary: tighter than the plan's wording, so a chunk that cannot be part of a token is written at once and the replay's timeline of comet log writes stays the golden's"
  - "A deploy fails on a non-zero exit, or on stderr that is not REDmod's `deploy has succeeded` line; empty stderr with no code is a success (the golden's DEPLOY_OK)"
  - "The seven keys: three at the parity commit (gog-launch-prefix-log-names-no-path, gog-comet-disabled-log-is-not-observed, gog-launch-runner-rejection-text-is-fixed) and four fix commits (gog-redmod-success-launches-the-game, gog-comet-redacts-tokens-across-chunks, gog-comet-stopped-on-every-launch-outcome, gog-redmod-logs-to-the-game-log-under-gog)"

requirements-completed: []  # STO-02 spans the whole of 92, 92.1 and 92.2 (D-20); this plan completes the launch half of SC1

duration: elapsed time not recorded, 2026-12-13 (cargo ran slowly beside the concurrent session)
completed: 2026-12-13
---

# Phase 92 Plan 24: GOG launch, comet and REDmod Summary

**`launch::launch` runs a GOG game through gogdl as a `SpawnClass::Game` process in the TS order, with comet beside it as a Helper that is stopped however the run ends, and the Cyberpunk REDmod deploy before it; `golden/launch` replays whole (`launch compared 56 floor 56`) and the four D-13 fixes are four commits and four keys.**

## What was built

- **Tracer (Task 1).** `launch::launch(ctx, &steps, LaunchRequest)` for a native mac game: game info, settings, the folder check, the prepare step, the known fix, the environment (wrapper, settings, known-fix, wine prepare; later wins), wrappers, wine flags, the argv, `playing`, and `run_gogdl` with `SpawnClassArg::Game`. `tests/launch_stub.rs` runs it over the real stub binary: the argv the stub records equals the `launch--darwin--native` golden's, the run is a Game, and the test prints `tracer gog launch launched=true class=game`.
- **Argv (`argv.rs`).** altExe beats targetExe beats the known fix's `exeOverride` (with the "not used" line); `--`-prefixed known-fix arguments are dropped with a warning; `1423049311` runs as `1597316373` with REDmod on; the parameters and `launcherArgs` go on unlexed (92-13's lexer refuses an open quote with `ArgvRefusal`, T-92-133; `launch` checks it before anything runs).
- **Steps (`steps.rs`).** The legendary steps, copied; the gog prepare hook is `prefix_updated_hook` (92-16 `setup::setup`, reusing `install_galaxy_dummy` and its empty-`winepath` skip, then the `launching` status).
- **Comet (`comet.rs`).** The skip rules in TS order (no username; `cometSupport === false`; credentials missing or incomplete: a Gog warning, the game still launches); argv per `games.ts:974-990` with `--quit` last; a `gog-comet` registrant for as long as it is in flight; `CometSink` replaces both tokens with `<redacted>` and honours `disableLogs`.
- **REDmod (`redmod.rs`).** `cyberpunk_mods`, `set_cyberpunk_mod_config` (installed store, refresh and `pushGameToLibrary`), and the deploy (Windows through `spawnAsync` with `cwd`, elsewhere through the wine command step with the `win` wine path).
- **Replay (Task 2).** `tests/launch_golden/mod.rs` is the rig (scripted runner for gogdl and comet, scripted launcher steps, recorders with one timeline) and `tests/golden_launch.rs` replays every case, with `LAUNCH_FLOOR`, the delta functions, and the extra tests (planted tokens `tok-PLANTED-24-*`, the REDmod ops, the bounded comet stop, the failed deploy, the log home of REDmod output).

## Counts and floor

- `golden/launch`: 56 cases, MANIFEST `{count: 56, floor: 56}` untouched; `launch compared 56 floor 56`. `gogFixtureRedaction` (once, on its own): 20 tests pass, `FILES_FLOOR` stays 725 (no fixture file was added; `deltas.json` existed).
- `tests/launch_stub.rs` 2, `tests/golden_launch.rs` 12, comet unit tests 7, `tests/scaffold.rs` 30. The whole `gamelib-gog` suite was run binary by binary on a machine loaded by the concurrent session (a single `cargo test` hit its wall-clock timeout during compilation, not in a test); every binary passes.

## The seven keys

| key | commit | cases | TS | Rust |
|---|---|---|---|---|
| `gog-launch-prefix-log-names-no-path` | parity | `setup--darwin--prefix-updated`, `setup--darwin--engine-refused` | `Created/Updated Wineprefix at <path>` in gamelib.log | `Created/Updated Wineprefix` (Prohibition 1) |
| `gog-comet-disabled-log-is-not-observed` | parity | `launch--darwin--comet-disable-logs` | the writer was handed the lines and dropped them (recorded) | a disabled log submits nothing, so none is observed |
| `gog-launch-runner-rejection-text-is-fixed` | parity | `launch--darwin--comet-runner-throws` | `Error: synthetic runner rejection` | `Error: runner binary is a stale flat layout` (a `RunError`, never a path) |
| `gog-redmod-success-launches-the-game` (a) | fix | `cyberpunk--darwin--redmod-stderr-success-quirk` | dialog, launched true, no gogdl call | no dialog, gogdl runs with `--prefer-task 0`; a failed deploy shows the dialog and answers false |
| `gog-comet-redacts-tokens-across-chunks` (b) | fix | `launch--darwin--comet-token-split-across-chunks` | lines `access=<10 chars>`, `<rest> end` | `access=`, `<redacted> end` |
| `gog-comet-stopped-on-every-launch-outcome` (c) | fix | `launch--darwin--comet-runner-throws` | comet never unregistered or killed | `Killing Comet!`, then unregister and kill, before the exception lines |
| `gog-redmod-logs-to-the-game-log-under-gog` (d) | fix | the four `cyberpunk--*--redmod-*` deploy cases | stdout in gamelib.log at Info; the warning had no Gog prefix | output in the game's log only; the warning is under Gog |

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `GogCredentials::refresh_token`**
- **Found during:** Task 1 (comet's argv needs the refresh token)
- **Issue:** `auth::credentials::GogCredentials` exposed `access_token`, `user_id` and `expires_in` only; its `text_field` is private, and `credentials.rs` is not in this plan's files.
- **Fix:** a five-line accessor beside the others, the only reader being comet's argv (never logged: the type's `Debug` is `<redacted>`).
- **Files modified:** `src-tauri/crates/gamelib-gog/src/auth/credentials.rs`
- **Commit:** 4858ce61c3

**2. [Rule 1 - Bug] A run that cannot start claimed the log's rotation**
- **Found during:** Task 2 (the `comet-runner-throws` replay)
- **Issue:** `writer.hand_off()` was called while building the run's options, so a run that failed before starting (no gogdl) had already taken the launch log's rotation and the exception lines were written without it.
- **Fix:** the gogdl binary is resolved before the hand-off; the exception lines carry the rotation, as the golden's do.
- **Files modified:** `src-tauri/crates/gamelib-gog/src/launch/mod.rs`
- **Commit:** e6df9fd059

**3. [Rule 1 - Bug] `gog_cyberpunk_mods` refused its argument inline, which the slice scaffold could not scan**
- **Found during:** the final full run (`tests/scaffold.rs`, `each_slices_route_arms_equal_its_lists_and_its_host_ops`: "arm gog_cyberpunk_mods has no `(op, args)`"); the scaffold test had passed at Task 1, before the ops existed.
- **Fix:** the arm calls a `no_args(op, args)` helper (the same fixed `<op>:bad-args` answer).
- **Files modified:** `src-tauri/crates/gamelib-gog/src/launch/mod.rs`
- **Commit:** e471722b5f

None else: the plan was executed as written, with the four decisions above as assumption-deltas.

## Known Stubs

None. (`LaunchRequest::no_gui` is carried for 92-26's facts and is read by nothing in this crate; it is a field of the request, not a stub.)

## Threat Flags

None beyond the plan's register: T-92-131 (tokens: `SENSITIVE_FLAGS` redacts the runner's own command line, fix (b), the planted-token test), T-92-132 (comet outliving the game: Helper, `gog-comet` registrant, fix (c), the paused-clock bound test), T-92-133 (the lexer refusal, checked before the run), T-92-135 (no path in a general line; REDmod output only in the game log, fix (d)).

## Owed forward

- "92.1: makes `getAvailableCyberpunkMods` and `setCyberpunkModConfig` native over the two CLI-only ops, moved to `ops`."
- "92.2: a synthetic 92-07 launch or comet transcript stays owed live to gate item 2; comet stays goldens-only (D-07)."

Also owed, from this plan's own findings:

- **92-26:** `GogHooks::launch` builds a `LaunchRequest` (app name, `LaunchArguments`, caller args, the funnel's log hand-off, the process's `RunnerHost`) and awaits `launch::launch(ctx, &GamelibLaunchSteps::new(ctx, hosts), request)`; the answer is `{launched, rotated}` and the exception path is already inside. It adds `launch/hooks.rs` and the `mod hooks;` line to `launch/mod.rs`, extends `tests/launch_golden/mod.rs` for `golden/hooks`, and owns the `-`-leading app name refusal (T-92-144) and the comet process and exit proofs (T-92-136: a real comet child through `gamelib-proc`, SIGKILL, the 5 s exit budget). Its stub cases add comet through the host env.
- **92-26:** `launch::steps::prefix_updated_hook` is the gog `launchHooks.prepareLaunch` (setup, then `launching`); `GogHooks` needs no copy of it.
- **92-25:** the seven delta keys above belong in the phase's delta ledger; `golden_launch.rs` holds them in `DELTAS` and `golden/launch/deltas.json` holds their reasons.
- **92.1:** `gog_cyberpunk_mods` is `[]` and answers `string[]`; `gog_set_cyberpunk_mod_config` is `[{enabled, modsToLoad}]` (strict: an extra member is `gog_set_cyberpunk_mod_config:bad-args`) and answers `null`; neither takes a host.
- **92.1:** the shell must hand `launch` a `GamelibLaunchSteps` built with `LaunchHosts { runner, prepare, tools }` from the process (this crate reads no environment); `prepare.wine` carries the Wine host's environment and the Darwin release.
- **Phase 99 (the first run on a machine):** nothing here ran a real gogdl or comet, a real Wine or CrossOver launch, or a real REDmod deploy. The production `GamelibLaunchSteps::prepare_wine_launch` (begin, hook, finish over `gamelib-launch`) is covered by the launch crate's own goldens and by the scripted replay of the hook, not by a replay of this crate's wiring of them; the tracer covers the native mac path over the real stub.

## Self-Check: PASSED

The nine files named in the frontmatter exist; the seven 92-24 commits are ancestors of HEAD; `golden/launch/MANIFEST.json` is untouched (`count 56`, `floor 56`); no 92-24 commit touches a shared, shell, TS or MANIFEST path. `cargo clippy -p gamelib-gog -p gamelib-gog-cli --all-targets --all-features --no-deps -- -D warnings`, `cargo fmt --check` and `gamelib-gog-cli`'s tests are clean; `prettier` is omitted (every path written is prettier-ignored or Rust).
