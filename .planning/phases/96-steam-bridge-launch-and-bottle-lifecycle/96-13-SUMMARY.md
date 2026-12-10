---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 13
subsystem: steam-bridge
tags: [steam-bridge, rustinvoke, helper-context, shutdown, rust, tauri-shell]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: helper registry, ProcHelperSpawner and the crate-owned runtime (96-04), the readiness machine ensure_for_launch (96-07), TcpHelperProbe (96-07), LaunchGuard and launch_guard (96-10)
provides:
  - "steambridge_helper_hosting (RUST_STEAMBRIDGE_HELPER_HOSTING): answers { hosting } from the Rust registry, the quit dialog's isBridgeHosting question (SC3, D-07)"
  - "steambridge_helper_stop (RUST_STEAMBRIDGE_HELPER_STOP): stops only the named appId's helper, answers { stopped }"
  - "helper/ops.rs: HELPER_HOSTING_OP, HELPER_STOP_OP, HelperStopArgs, hosting_op, stop_op, ready_error_word, ensure_with_guard, ensure_guarded"
  - "prod.rs SystemHelperClock: 50 ms sleep slices that answer ShuttingDown as soon as shutdown begins"
  - "steambridge_dispatch.rs: helper_ctx / helper_ctx_over (boot, no I/O), ShellSteamApiPin, ShellOfflineChoice, ShellNoticeSeq, ShellHelperLibrary, BackgroundSteamOpener, on_sidecar_eof_stop_helpers"
  - "the sidecar's stdout EOF stops every helper; channel pins at 256"
affects: [96-15 ensure, other-session and Play-here ops (build on this context and helper::ops), 96-17 TS cutover (first TS caller of both channels)]

actuals:
  tokens: 15700
  tasks: 3
  commits: 3
plan_head_before: 82d039c51553dd6857dead6a958f4d8b9da0028b
plan_head_after: 18e499d51c378f584a0356d19feb856fa5ac823d
commits: 3

tech-stack:
  added: []
  patterns:
    - "The helper context is built in two steps: helper_ctx_over takes the ports that need an AppHandle as arguments and is pure, so a test builds the real production context over a path that does not exist; helper_ctx supplies the AppHandle ports"
    - "A wait that must notice a quit is taken in slices of at most 50 ms against the shutdown token (SystemHelperClock, the pin wait)"
    - "A thread that need not finish before exit holds no Registrant, and its doc line says why (the pin resolve thread: gamelib_depot writes its cache by temp file and rename)"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/helper/ops.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src-tauri/src/steaminstall_dispatch.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts

key-decisions:
  - "The helper binary path in the boot context is the lexical guard only (absolute, no climbing, named steam-bridge-helper), not guarded_bundled_helper's file lookup. The plan says the boot does no I/O and T-96-29 says handles only; a bundled file that is not there fails at the first spawn (helper:spawn-failed) and ShellHelperRun still does the full lookup per run."
  - "The pin, loginusers and notice-seq ports log through shell_log, not the log crate: the shell has no log dependency and shell_log is what reaches gamelib.log. The TS-parity text of each line is kept."
  - "The pin's wait is taken in 50 ms slices and ends as soon as shutdown begins (a quit mid-wait must not sit out 10 s inside a steambridge Registrant). The late-finish line is logged once per launch that gave up, by the resolve thread."
  - "ensure wiring lives in helper/ops.rs (ensure_with_guard / ensure_guarded), not in the shell: 96-15's ensure op calls ensure_guarded and answers an Err with ready_error_word."

patterns-established:
  - "A shutdown verdict from LaunchGuard::check stops the ensure call before any spawn by answering the guard as 'playing', and the wrapper then reports ReadyError::ShuttingDown instead of the other-session-playing answer"

requirements-completed: [STM-04]

coverage:
  - id: D1
    description: "steambridge_helper_hosting runs from the TS contract through the shell into the crate's registry: not-ready before boot, bad-args on any argument, { hosting } following the registry"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/helper/ops.rs#hosting_follows_the_registry"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#steambridge_helper_hosting_answers_over_the_installed_helper_context"
        status: pass
    human_judgment: false
  - id: D2
    description: "steambridge_helper_stop stops only the named appId's helper and answers { stopped }; a malformed or unknown-member payload answers bad-args"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/helper/ops.rs#stop_ends_only_the_named_app_ids_helper"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#steambridge_helper_stop_stops_only_the_named_app"
        status: pass
    human_judgment: false
  - id: D3
    description: "The boot builds the helper context from plain handles over a path that does not exist and spawns nothing; the state root is user_data/steam-bridge, pinned against the TS formula"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#boot_builds_the_helper_context_over_a_path_that_does_not_exist_and_spawns_nothing"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#the_helper_context_reads_its_two_facts_the_way_the_ts_does"
        status: pass
    human_judgment: false
  - id: D4
    description: "The pin port shares one in-flight resolve, waits at most 10 s, accepts a path only from a pinned source that is absolute, ends in /libsteam_api.dylib and holds no NUL or newline, and answers None off macOS with no resolve"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#two_concurrent_resolves_share_one_in_flight_resolve"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#a_launch_after_a_timed_out_one_shares_the_resolve_still_in_flight"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#the_pin_reply_parse_is_the_ts_parse"
        status: pass
    human_judgment: false
  - id: D5
    description: "SystemHelperClock sleeps in short slices and answers ShuttingDown within 100 ms of a cancelled shutdown, including a sleep already in flight"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/prod.rs#the_system_clock_sleeps_in_slices_and_ends_at_once_on_a_cancelled_shutdown"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/prod.rs#a_sleep_in_flight_wakes_when_shutdown_begins"
        status: pass
    human_judgment: false
  - id: D6
    description: "Steam is opened in the background on macOS (/usr/bin/open -g, steam:// URLs only); the sidecar's stdout EOF stops every helper and a source test pins the call after the install-finish settle"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#the_background_open_runs_open_dash_g_and_only_for_steam_urls"
        status: pass
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#the_sidecar_eof_stops_every_helper"
        status: pass
    human_judgment: false
  - id: D7
    description: "The channel pins move 254 -> 256 and both channels are proven and schema-cased"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts#has a case for every channel"
        status: pass
      - kind: unit
        ref: "src/backend/__tests__/tauriShellSource.test.ts"
        status: pass
    human_judgment: false
  - id: D8
    description: "Carry-forward from 96-07 and 96-10: both ReadyError variants have a fixed word; the guard is built per ensure call; a shutdown during the guard's 2,000 ms settle ends the call as a shutdown with nothing spawned"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/helper/ops.rs#a_shutdown_during_the_sign_in_settle_is_a_shutdown_not_a_launch"
        status: pass
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/src/helper/ops.rs#both_ready_errors_have_their_own_fixed_word"
        status: pass
    human_judgment: false
---

# Phase 96 Plan 13: The helper on the wire Summary

**steambridge_helper_hosting and steambridge_helper_stop answer from the Rust registry over a boot-installed helper context (gamelib-proc spawner, loopback probe, shutdown-aware clock, single-flight pin port), and the sidecar's stdout EOF stops every helper.**

## Tasks

| Task | Name | Commit |
| ---- | ---- | ------ |
| 1 | Tracer: steambridge_helper_hosting from the TS contract through the shell into the Rust registry | de8b47e700 |
| 2 | The production helper ports, steambridge_helper_stop and the sidecar-EOF stop | 5a90decd45 |
| 3 | The channel pins move by exactly two | 18e499d51c |

## What was built

- **Wire.** `RUST_STEAMBRIDGE_HELPER_HOSTING` (no arguments) and `RUST_STEAMBRIDGE_HELPER_STOP` (`{ appId }`, strict) in the TS contract, regenerated `ipc_contract.rs`, `rust_dispatch` arms, `rpc_steambridge_helper_hosting` and `rpc_steambridge_helper_stop`. Both run behind `ops::dispatch`, so they hold the `steambridge` Registrant and answer `steambridge:shutting-down` once shutdown began. `OPS` holds ten ops.
- **Context.** `helper_ctx_over` / `helper_ctx` build the one `HelperCtx` at boot from handles: `ProcHelperSpawner` over `global()`, `TcpHelperProbe`, `SystemHelperClock`, the pin, offline-choice, notice-seq and title ports, `BackgroundSteamOpener` (`/usr/bin/open -g` through `gamelib-proc` on macOS, `steam://` only; `ShellOpener` elsewhere), `ShellHelperRun::new`, the lexically guarded bundled path and state root `<user_data>/steam-bridge`. No file is read, nothing is spawned, the runtime is not built.
- **Pin port.** One in-flight resolve shared by concurrent callers and by a launch after a timed-out one, a 10 s wait taken in 50 ms slices, the strict reply parse of `steamApiPin.ts`, and its UNPINNED and late log lines. The resolve thread holds no Registrant: `gamelib_depot`'s cache write is a temp file renamed into place (`steam_api_pin.rs`, "renamed into place, so a reader never sees a partial file"), so an exit mid-fetch leaves no partial file.
- **EOF stop.** `on_sidecar_eof_stop_helpers` runs after the install-finish settle in `sidecar.rs`; a source test pins the call and its order.

## Carry-forward checklist

- [x] 96-07: both `ReadyError` variants worded (`ready_error_word`: `steambridge:shutting-down`; the spawn's own `helper:*` word) and tested, including a missing binary and a refused spawn.
- [x] 96-07: readiness wired to `other_session::launch_guard` (`ensure_guarded`).
- [x] 96-07: the production clock wakes on shutdown (`SystemHelperClock`, tested with a sleep in flight).
- [x] 96-07: `TcpHelperProbe` is the production probe.
- [x] 96-10: a fresh `LaunchGuard` per ensure call (`ensure_guarded` builds it, never caches it).
- [x] 96-10: `Unknown("shutting-down")` is a shutdown, not a launch: the call stops before any spawn and answers `ReadyError::ShuttingDown` (tested with the guard primed on a signed-out reading, then shutdown during the settle).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Boot helper path is the lexical guard only**
- **Found during:** Task 1
- **Issue:** `guarded_bundled_helper` canonicalizes the path (a file lookup), against "no I/O at boot" and T-96-29.
- **Fix:** split out `lexically_guarded_bundled_helper` (`pub(crate)`) and used it for `HelperCtx.helper_path`; `ShellHelperRun` keeps the full lookup. A missing file fails at the first spawn.
- **Files modified:** src-tauri/src/steaminstall_dispatch.rs, src-tauri/src/steambridge_dispatch.rs
- **Commit:** de8b47e700

**2. [Rule 3 - Blocking] Shell ports log with shell_log**
- **Issue:** the shell crate has no `log` dependency (the crate-side ports use it).
- **Fix:** the pin, loginusers and notice-seq ports use `shell_log`; texts kept.
- **Commit:** 5a90decd45

**3. [Rule 2 - Missing critical] The pin wait observes shutdown**
- **Issue:** a plain 10 s condvar wait inside an op's Registrant would outlast the 3.5 s drain budget.
- **Fix:** the wait is sliced against the shutdown token (test: a wait ends within 2 s of a cancel).
- **Commit:** 5a90decd45

**4. [Rule 3 - Blocking] Task 1 also added ShellOpener::new and ShellHelperRun::new**
- The plan lists these under Task 2; Task 1's context needed both handles, so they landed in the tracer commit.

**5. [Rule 3 - Blocking] A third pin file needed a case list**
- `rustInvokeSchemas.test.ts` has a "has a case for every channel" test over `RUST_STEAMBRIDGE_CHANNELS`; both channels got schema cases in Task 3 (the plan names only the counts and the proven list).

## Deferred Issues

Two out-of-scope findings are in `deferred-items.md` (one pre-existing `steamlaunch_dispatch` test failure; pre-existing shell clippy errors in files this plan did not touch).

## Known Stubs

None. The tracer's stand-in ports were replaced by the production ports in Task 2.

## Self-Check: PASSED
