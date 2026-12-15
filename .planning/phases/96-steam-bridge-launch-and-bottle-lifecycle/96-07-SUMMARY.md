---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 07
subsystem: steam-bridge-helper
tags: [rust, steambridge, helper, readiness, loopback-probe, wait-notice]

requires:
  - phase: 96-04
    provides: "helper::spawn::ensure_spawned, helper::registry (Entry, Registry), the HelperCtx ports and tests/helper_ports"
provides:
  - "helper::probe::TcpHelperProbe: the production loopback probe (HEALTH, HELLO with the probe role byte, WHOAMI)"
  - "helper::ready::{ensure_ready, ensure_for_launch, EnsureAnswer, EnsureOptions, ReadyStatus, ReadyError}: the readiness machine and the launch composition"
  - "helper::wait_notice::WaitNotice: the in-app Waiting-for-Steam notice (begin once, end with a newer seq)"
  - "tests/helper_ports additions: ScriptedProbe, timed line and exit delivery on the virtual clock, scheduled shutdown, CountingSeq, ScriptedOffline, ScriptedLibrary, ScriptedPin, listen/ready/init-failed line builders"
affects: [96-08, 96-12, 96-13]

actuals:
  tokens: 26000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "Every wait of the readiness machine goes through HelperClock; LISTEN and READY are polled in 25 ms clock slices"
    - "Timed fixture delivery: ScriptedSpawner::on_clock schedules each scripted line at spawn time + offset on the VirtualClock, fired by the next sleep that reaches it"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/helper/probe.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/ready/tests.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/wait_notice.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_probe_loopback.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/helper/mod.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_ports/mod.rs

key-decisions:
  - "ReadyError has a second variant, Spawn(SpawnError), beside ShuttingDown: the TS call rejected when a spawn threw, so a missing helper binary or a refused spawn is an Err the caller (96-13) words, not a fabricated unreachable answer"
  - "The non-numeric appId answer and its log line name no argument (T-28-04): error is the fixed 'Invalid appId' (the TS echoed the id in both places). 96-12 records this delta"
  - "A socket closed by the helper ends the probe at once with the same result a silent stage gives (a closed WHOAMI is whoami_timed_out: true), so the poll loop treats a died helper exactly as the TS did after its timer"
  - "ensure_ready's EnsureOptions has no start_steam hook: Steam is opened through ctx.opener on darwin only (the TS default arm), the failure logged as a word"
  - "A whole-number notice seq is emitted as a JSON integer, a fraction stays a float, so a replay compares equal to a TS recording"

patterns-established:
  - "ensure_for_launch builds a WaitNotice, borrows it into the on_waiting closure inside a block, and ends it after the block, so every return path (answer, error, shutdown) ends the notice"

requirements-completed: [STM-04]

duration: 55min
completed: 2026-12-10
status: complete
commits: 3
plan_head_before: 3d5213510ba56a0228154106123b49a53d38c24c
plan_head_after: 85a95414d5280993c902b8af37e051c6cb2e115c
---

# Phase 96 Plan 07: Helper readiness machine in Rust Summary

**`ensureBridgeHelperReady` and `ensureLaunchHelperReady` ported to Rust over scripted ports and a virtual clock, plus a real 127.0.0.1 loopback probe proven against a TcpListener stand-in.**

## Accomplishments

- **Tracer (Task 1).** `TcpHelperProbe` connects to `127.0.0.1:<port>` only, sends HEALTH, then HELLO (64-hex secret plus the probe role byte), then WHOAMI. One 250 ms deadline covers the connect through HELLO; a fresh 1,500 ms deadline starts when HELLO is answered. An oversize frame, a wrong request id, a refused connection or a socket error end the probe not ok; a refused HELLO is `auth_ok: false`; WHOAMI refusals with one reason byte set `accessor_missing`, `not_signed_in` or `not_logged_on`. `tests/helper_probe_loopback.rs` runs 11 cases against a scripted `std::net::TcpListener` (timings asserted as at least the stage bound and at most 3x it).
- **Readiness machine (Task 2).** `ready::ensure_ready` follows the TS arm for arm: digits check, InitFlat-failed stop, pin resolved at most once per call and only when a spawn will happen, guard before every real-AppID spawn that does not reuse a live entry, reused-480 restart, bounded Steam wait (Steam opened once on darwin, fresh helper per interval, budget checked before each spawn), then unreachable / ready / accessor-missing / identity-only / 480-fallback arms with the TS log texts and `steamBridgeSetupRequired` frames. 6 x 250 ms LISTEN wait, 20,000 ms READY wait (logged, probed anyway), six probe polls 250 ms apart.
- **Launch composition (Task 3).** `ensure_for_launch` builds a `WaitNotice` (begin once on the first Steam-state hold, end on every return path with a newer seq), the lazy offline-by-choice closure (`offline || OfflineChoice != Some(false)`) and forwards the guard.
- New unit tests over virtual time (36 in `ready/tests.rs`, 4 in `wait_notice.rs`) plus 11 loopback tests; the full `gamelib-steambridge` suite, clippy `-D warnings`, `cargo fmt --check` and `steamBridgeInstallPortComplete.test.ts` (83 tests, crate source rules) are green.

## Task Commits

1. Task 1 (tracer): `7800d003f` production probe over a real loopback stand-in
2. Task 2: `e55119d5c` readiness state machine over ports and virtual time
3. Task 3: `85a95414d` launch composition with the wait notice and offline-by-choice

## Deviations from Plan

### Auto-fixed Issues

None. Judgment calls inside the plan's room are listed under key-decisions (the `ReadyError::Spawn` variant, the closed-socket mapping, the notice seq as an integer). The tests live in `src/helper/ready/tests.rs` (declared `#[cfg(test)] mod tests;` at the foot of `ready.rs`, so they still run as `helper::ready::tests::*`) rather than inline, to keep `ready.rs` readable.

**Tracer gate:** the `<verify>` is automated-only, so it was re-run end to end after the tracer commit and passed; expansion continued.

## Carry-forward for later plans

- **96-12 (goldens).** The non-numeric appId case answers `error: "Invalid appId"` (TS: `Invalid appId: "<id>"`) and its log line has no argument. A spawn failure is `Err(ReadyError::Spawn(..))`, where the TS rejected. LISTEN/READY waits poll in 25 ms clock slices, so a golden that compares recorded sleep durations (rather than outcomes, frames and logs) will differ there.
- **96-13 (the op).** Map `ReadyError::ShuttingDown` and `ReadyError::Spawn(word)` to the op's reply; wire the `guard` to 96-10's `other_session::launch_guard`; the production `HelperClock` must wake on shutdown and the `HelperProbe` to inject is `TcpHelperProbe`.
- No new golden family was added, so `steamBridgeInstallPortComplete.test.ts` needed no `KEPT` row.

## Known Stubs

None.

## Threat Flags

None. The probe adds a loopback client only (T-96-15, mitigated: no host argument, appId-matched LISTEN port, wrong id and oversize frame end the probe). T-96-16 (refused HELLO never reaches the 480 fallback) and T-96-17 (budget checked before every respawn, every wait on the clock port) are pinned by unit tests.

## Self-Check: PASSED

- FOUND: probe.rs, ready.rs, ready/tests.rs, wait_notice.rs, helper_probe_loopback.rs
- FOUND commits: 7800d003f, e55119d5c, 85a95414d
- `grep -c 'impl HelperProbe for TcpHelperProbe'` = 1; `pub fn ensure_ready` = 1; `pub fn ensure_for_launch` = 1; `bridge-wait-end` in wait_notice.rs >= 1; `std::thread::sleep|Condvar` in ready.rs = 0
